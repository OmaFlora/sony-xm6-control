//! Capa de abstracción de backends de ejecución para la CLI `xm6`.
//!
//! Define el trait [`crate::backend::CommandBackend`] y sus dos implementaciones:
//! - [`crate::backend::DirectBackend`]: abre una conexión RFCOMM directa (o el simulador `--mock`) a través de
//!   [`xm6_core::Xm6Client`]. Ideal para usos puntuales o depuración de protocolo con `--debug-protocol`.
//! - [`crate::backend::DaemonBackend`]: delega cada operación en un daemon `xm6d` local mediante [`xm6_daemon::IpcClient`],
//!   compatible con Unix Domain Sockets (Linux/macOS) y Named Pipes (Windows).

use crate::cli::{Cli, Commands};
use crate::error::{CliError, CliResult};
use std::time::Duration;
use xm6_core::commands::opcode;
use xm6_core::{
    AutoPowerOffTimeout, DeviceInfo, DeviceState, DseeMode, EqCapabilities, EqPreset, EqState,
    HexLogger, IpcCommand, IpcPayload, MultipointState, NoiseControlState, Profile, ProtocolEvent,
    SpeakToChatState, SystemSettings, Xm6Client,
};
use xm6_daemon::IpcClient;
use xm6_transport::{
    find_default_xm6_address, open_native_transport, DynamicTransport, MockTransport,
};

/// Abstracción unificada de comandos implementada tanto por RFCOMM directo como por IPC de `xm6d`.
pub trait CommandBackend {
    /// Obtiene el estado completo del auricular (`refresh = true` fuerza relectura RFCOMM en daemon).
    fn get_state(&mut self, refresh: bool) -> CliResult<DeviceState>;
    /// Aplica una nueva configuración de control de ruido y devuelve el estado confirmado.
    fn set_noise_control(&mut self, nc: NoiseControlState) -> CliResult<NoiseControlState>;
    /// Lee el estado actual del ecualizador y, si está disponible, sus capacidades.
    fn get_eq(&mut self) -> CliResult<(EqState, Option<EqCapabilities>)>;
    /// Cambia el preset activo del ecualizador y devuelve el estado resultante.
    fn set_eq_preset(&mut self, preset: EqPreset) -> CliResult<EqState>;
    /// Configura las 10 bandas en dB sobre un preset editable (`Custom`/`Custom1`/`Custom2`).
    fn set_eq_bands(&mut self, preset: EqPreset, bands: &[i8; 10]) -> CliResult<EqState>;
    /// Consulta el modo actual de DSEE Extreme.
    fn get_dsee(&mut self) -> CliResult<DseeMode>;
    /// Cambia el modo de DSEE Extreme y devuelve el valor confirmado.
    fn set_dsee(&mut self, mode: DseeMode) -> CliResult<DseeMode>;
    /// Consulta el estado completo de Speak-to-Chat.
    fn get_speak_to_chat(&mut self) -> CliResult<SpeakToChatState>;
    /// Actualiza Speak-to-Chat y devuelve el estado confirmado.
    fn set_speak_to_chat(&mut self, stc: SpeakToChatState) -> CliResult<SpeakToChatState>;
    /// Consulta los 4 ajustes de sistema (detección de uso, auto-apagado, táctil, sidetone).
    fn get_system(&mut self) -> CliResult<SystemSettings>;
    /// Cambia la pausa automática al quitarse los auriculares y devuelve el resumen de sistema.
    fn set_pause_when_taken_off(&mut self, enabled: bool) -> CliResult<SystemSettings>;
    /// Configura el temporizador de apagado automático y devuelve el resumen de sistema.
    fn set_auto_power_off(&mut self, timeout: AutoPowerOffTimeout) -> CliResult<SystemSettings>;
    /// Activa o desactiva el panel táctil y devuelve el resumen de sistema.
    fn set_touch_panel(&mut self, enabled: bool) -> CliResult<SystemSettings>;
    /// Activa o desactiva el sidetone y devuelve el resumen de sistema.
    fn set_sidetone(&mut self, enabled: bool) -> CliResult<SystemSettings>;
    /// Consulta el estado de Multipoint y su lista de dispositivos.
    fn get_multipoint(&mut self) -> CliResult<MultipointState>;
    /// Activa o desactiva Multipoint y devuelve el estado actualizado.
    fn set_multipoint_enabled(&mut self, enabled: bool) -> CliResult<MultipointState>;
    /// Conmuta la reproducción activa Multipoint a la MAC indicada.
    fn switch_multipoint(&mut self, address: &str) -> CliResult<MultipointState>;
    /// Desconecta el host Multipoint identificado por su dirección MAC.
    fn disconnect_multipoint(&mut self, address: &str) -> CliResult<MultipointState>;
    /// Aplica un perfil JSON completo y devuelve la instantánea resultante.
    fn apply_profile(&mut self, profile: Profile) -> CliResult<DeviceState>;
    /// Escucha eventos en tiempo real invocando `on_event` hasta alcanzar `max_events` (0 = infinito).
    fn monitor(
        self: Box<Self>,
        max_events: usize,
        json: bool,
        on_event: &mut dyn FnMut(&ProtocolEvent) -> CliResult<()>,
    ) -> CliResult<()>;
}

/// Backend directo sobre Bluetooth RFCOMM (o simulador en memoria) dueño de un [`Xm6Client`].
pub struct DirectBackend {
    client: Xm6Client<DynamicTransport>,
    info: DeviceInfo,
    is_mock: bool,
}

impl DirectBackend {
    /// Abre el transporte directo (mock o nativo), configura el logger y ejecuta el handshake MDR v2.
    ///
    /// En modo `--mock` con `monitor`, pre-inyecta dos notificaciones de muestra (batería y NC/AMB)
    /// para que `xm6 --mock monitor` produzca salida inmediata y verificable.
    pub fn connect(cli: &Cli) -> CliResult<Self> {
        let logger = HexLogger::from_flags(cli.debug_protocol, cli.log_file.as_deref())
            .map_err(|e| CliError::Protocol(format!("no se pudo configurar logger de protocolo: {e}")))?;

        let transport = if cli.mock {
            let mut mock = MockTransport::default();
            if matches!(cli.command, Commands::Monitor { .. }) {
                mock.push_notification(vec![opcode::BATTERY_NTFY_STATUS, 0x00, 82, 0x00]);
                mock.push_notification(vec![
                    opcode::NCASM_NTFY_PARAM,
                    0x19,
                    0x01,
                    0x01,
                    0x01,
                    0x01,
                    14,
                    0x00,
                    0x00,
                ]);
            }
            DynamicTransport(Box::new(mock))
        } else {
            let address = match &cli.address {
                Some(addr) => addr.clone(),
                None => find_default_xm6_address()?,
            };
            DynamicTransport(open_native_transport(&address, cli.channel)?)
        };

        let mut client =
            Xm6Client::new(transport).with_timeout(Duration::from_millis(cli.timeout_ms));
        if let Some(l) = logger {
            client = client.with_logger(l);
        }
        let info = client.connect_and_init()?;

        Ok(Self {
            client,
            info,
            is_mock: cli.mock,
        })
    }
}

impl Drop for DirectBackend {
    fn drop(&mut self) {
        let _ = self.client.disconnect();
    }
}

impl CommandBackend for DirectBackend {
    fn get_state(&mut self, _refresh: bool) -> CliResult<DeviceState> {
        Ok(self.client.fetch_full_state(self.info.clone()))
    }

    fn set_noise_control(&mut self, nc: NoiseControlState) -> CliResult<NoiseControlState> {
        Ok(self.client.set_noise_control(nc)?)
    }

    fn get_eq(&mut self) -> CliResult<(EqState, Option<EqCapabilities>)> {
        let eq = self.client.get_eq()?;
        let cap = self.client.get_eq_capability().ok();
        Ok((eq, cap))
    }

    fn set_eq_preset(&mut self, preset: EqPreset) -> CliResult<EqState> {
        Ok(self.client.set_eq_preset(preset)?)
    }

    fn set_eq_bands(&mut self, preset: EqPreset, bands: &[i8; 10]) -> CliResult<EqState> {
        Ok(self.client.set_eq_bands(preset, bands)?)
    }

    fn get_dsee(&mut self) -> CliResult<DseeMode> {
        Ok(self.client.get_dsee()?)
    }

    fn set_dsee(&mut self, mode: DseeMode) -> CliResult<DseeMode> {
        Ok(self.client.set_dsee(mode)?)
    }

    fn get_speak_to_chat(&mut self) -> CliResult<SpeakToChatState> {
        Ok(self.client.get_speak_to_chat()?)
    }

    fn set_speak_to_chat(&mut self, stc: SpeakToChatState) -> CliResult<SpeakToChatState> {
        Ok(self.client.set_speak_to_chat(stc)?)
    }

    fn get_system(&mut self) -> CliResult<SystemSettings> {
        Ok(self.client.get_system_settings())
    }

    // Nota: los setters de sistema/multipoint en modo directo releen el bloque completo
    // para ofrecer la misma salida consistente que `DaemonBackend` (que lee su caché).
    fn set_pause_when_taken_off(&mut self, enabled: bool) -> CliResult<SystemSettings> {
        self.client.set_pause_when_taken_off(enabled)?;
        Ok(self.client.get_system_settings())
    }

    fn set_auto_power_off(&mut self, timeout: AutoPowerOffTimeout) -> CliResult<SystemSettings> {
        self.client.set_auto_power_off(timeout)?;
        Ok(self.client.get_system_settings())
    }

    fn set_touch_panel(&mut self, enabled: bool) -> CliResult<SystemSettings> {
        self.client.set_touch_panel(enabled)?;
        Ok(self.client.get_system_settings())
    }

    fn set_sidetone(&mut self, enabled: bool) -> CliResult<SystemSettings> {
        self.client.set_sidetone(enabled)?;
        Ok(self.client.get_system_settings())
    }

    fn get_multipoint(&mut self) -> CliResult<MultipointState> {
        Ok(self.client.get_multipoint_state())
    }

    fn set_multipoint_enabled(&mut self, enabled: bool) -> CliResult<MultipointState> {
        self.client.set_multipoint_enabled(enabled)?;
        Ok(self.client.get_multipoint_state())
    }

    fn switch_multipoint(&mut self, address: &str) -> CliResult<MultipointState> {
        self.client.switch_multipoint_device(address)?;
        Ok(self.client.get_multipoint_state())
    }

    fn disconnect_multipoint(&mut self, address: &str) -> CliResult<MultipointState> {
        self.client.disconnect_multipoint_device(address)?;
        Ok(self.client.get_multipoint_state())
    }

    fn apply_profile(&mut self, profile: Profile) -> CliResult<DeviceState> {
        Ok(self.client.apply_profile(&profile, self.info.clone())?)
    }

    fn monitor(
        mut self: Box<Self>,
        max_events: usize,
        json: bool,
        on_event: &mut dyn FnMut(&ProtocolEvent) -> CliResult<()>,
    ) -> CliResult<()> {
        if !json {
            println!(
                "Escuchando eventos MDR v2 en {} (Ctrl+C para salir)...",
                self.info.model_name.as_deref().unwrap_or("WH-1000XM6")
            );
        }
        let mut count = 0usize;
        loop {
            if let Some(ev) = self.client.poll_event(Duration::from_millis(500))? {
                on_event(&ev)?;
                count += 1;
                if max_events > 0 && count >= max_events {
                    break;
                }
            } else if self.is_mock {
                break;
            }
        }
        Ok(())
    }
}

/// Backend IPC v1 multiplataforma que conversa con un daemon local compartido `xm6d`.
pub struct DaemonBackend {
    ipc: IpcClient,
}

impl DaemonBackend {
    /// Conecta el cliente IPC al `endpoint` (socket Unix en Linux/macOS o Named Pipe en Windows).
    pub fn connect(endpoint: &str) -> CliResult<Self> {
        Ok(Self {
            ipc: IpcClient::connect(endpoint)?,
        })
    }

    /// Envía un comando IPC esperando [`IpcPayload::State`] como respuesta.
    fn expect_state(&mut self, cmd: IpcCommand) -> CliResult<DeviceState> {
        match self.ipc.request(cmd)? {
            IpcPayload::State(s) => Ok(s),
            other => Err(CliError::Protocol(format!(
                "respuesta IPC inesperada (esperado State): {other:?}"
            ))),
        }
    }

    /// Envía un comando IPC esperando [`IpcPayload::System`] como respuesta.
    fn expect_system(&mut self, cmd: IpcCommand) -> CliResult<SystemSettings> {
        match self.ipc.request(cmd)? {
            IpcPayload::System(s) => Ok(s),
            other => Err(CliError::Protocol(format!(
                "respuesta IPC inesperada (esperado System): {other:?}"
            ))),
        }
    }

    /// Envía un comando IPC esperando [`IpcPayload::Multipoint`] como respuesta.
    fn expect_multipoint(&mut self, cmd: IpcCommand) -> CliResult<MultipointState> {
        match self.ipc.request(cmd)? {
            IpcPayload::Multipoint(m) => Ok(m),
            other => Err(CliError::Protocol(format!(
                "respuesta IPC inesperada (esperado Multipoint): {other:?}"
            ))),
        }
    }
}

impl CommandBackend for DaemonBackend {
    fn get_state(&mut self, refresh: bool) -> CliResult<DeviceState> {
        let cmd = if refresh {
            IpcCommand::RefreshState
        } else {
            IpcCommand::GetState
        };
        self.expect_state(cmd)
    }

    fn set_noise_control(&mut self, nc: NoiseControlState) -> CliResult<NoiseControlState> {
        match self.ipc.request(IpcCommand::SetNoiseControl(nc))? {
            IpcPayload::NoiseControl(updated) => Ok(updated),
            other => Err(CliError::Protocol(format!(
                "respuesta IPC inesperada: {other:?}"
            ))),
        }
    }

    fn get_eq(&mut self) -> CliResult<(EqState, Option<EqCapabilities>)> {
        let state = self.expect_state(IpcCommand::GetState)?;
        let eq = state.eq.ok_or_else(|| {
            CliError::NotConnected("el daemon aún no tiene estado de EQ disponible".into())
        })?;
        Ok((eq, state.eq_capabilities))
    }

    fn set_eq_preset(&mut self, preset: EqPreset) -> CliResult<EqState> {
        match self.ipc.request(IpcCommand::SetEqPreset(preset))? {
            IpcPayload::Eq(updated) => Ok(updated),
            other => Err(CliError::Protocol(format!(
                "respuesta IPC inesperada: {other:?}"
            ))),
        }
    }

    fn set_eq_bands(&mut self, preset: EqPreset, bands: &[i8; 10]) -> CliResult<EqState> {
        match self.ipc.request(IpcCommand::SetEqBands {
            preset,
            bands_db: *bands,
        })? {
            IpcPayload::Eq(updated) => Ok(updated),
            other => Err(CliError::Protocol(format!(
                "respuesta IPC inesperada: {other:?}"
            ))),
        }
    }

    fn get_dsee(&mut self) -> CliResult<DseeMode> {
        let state = self.expect_state(IpcCommand::GetState)?;
        state.dsee.ok_or_else(|| {
            CliError::NotConnected("el daemon aún no tiene estado de DSEE disponible".into())
        })
    }

    fn set_dsee(&mut self, mode: DseeMode) -> CliResult<DseeMode> {
        match self.ipc.request(IpcCommand::SetDsee(mode))? {
            IpcPayload::Dsee(updated) => Ok(updated),
            other => Err(CliError::Protocol(format!(
                "respuesta IPC inesperada: {other:?}"
            ))),
        }
    }

    fn get_speak_to_chat(&mut self) -> CliResult<SpeakToChatState> {
        let state = self.expect_state(IpcCommand::GetState)?;
        state.speak_to_chat.ok_or_else(|| {
            CliError::NotConnected(
                "el daemon aún no tiene estado de Speak-to-Chat disponible".into(),
            )
        })
    }

    fn set_speak_to_chat(&mut self, stc: SpeakToChatState) -> CliResult<SpeakToChatState> {
        match self.ipc.request(IpcCommand::SetSpeakToChat(stc))? {
            IpcPayload::SpeakToChat(updated) => Ok(updated),
            other => Err(CliError::Protocol(format!(
                "respuesta IPC inesperada: {other:?}"
            ))),
        }
    }

    fn get_system(&mut self) -> CliResult<SystemSettings> {
        let state = self.expect_state(IpcCommand::GetState)?;
        state.system.ok_or_else(|| {
            CliError::NotConnected("el daemon aún no tiene ajustes de sistema disponibles".into())
        })
    }

    fn set_pause_when_taken_off(&mut self, enabled: bool) -> CliResult<SystemSettings> {
        self.expect_system(IpcCommand::SetPauseWhenTakenOff(enabled))
    }

    fn set_auto_power_off(&mut self, timeout: AutoPowerOffTimeout) -> CliResult<SystemSettings> {
        self.expect_system(IpcCommand::SetAutoPowerOff(timeout))
    }

    fn set_touch_panel(&mut self, enabled: bool) -> CliResult<SystemSettings> {
        self.expect_system(IpcCommand::SetTouchPanel(enabled))
    }

    fn set_sidetone(&mut self, enabled: bool) -> CliResult<SystemSettings> {
        self.expect_system(IpcCommand::SetSidetone(enabled))
    }

    fn get_multipoint(&mut self) -> CliResult<MultipointState> {
        let state = self.expect_state(IpcCommand::RefreshState)?;
        state.multipoint.ok_or_else(|| {
            CliError::NotConnected("el daemon aún no tiene estado Multipoint disponible".into())
        })
    }

    fn set_multipoint_enabled(&mut self, enabled: bool) -> CliResult<MultipointState> {
        self.expect_multipoint(IpcCommand::SetMultipointEnabled(enabled))
    }

    fn switch_multipoint(&mut self, address: &str) -> CliResult<MultipointState> {
        self.expect_multipoint(IpcCommand::SwitchMultipointDevice {
            address: address.to_string(),
        })
    }

    fn disconnect_multipoint(&mut self, address: &str) -> CliResult<MultipointState> {
        self.expect_multipoint(IpcCommand::DisconnectMultipointDevice {
            address: address.to_string(),
        })
    }

    fn apply_profile(&mut self, profile: Profile) -> CliResult<DeviceState> {
        self.expect_state(IpcCommand::ApplyProfile(profile))
    }

    fn monitor(
        self: Box<Self>,
        max_events: usize,
        json: bool,
        on_event: &mut dyn FnMut(&ProtocolEvent) -> CliResult<()>,
    ) -> CliResult<()> {
        if !json {
            println!("Suscrito a eventos en vivo desde xm6d (Ctrl+C para salir)...");
        }
        let mut count = 0usize;
        let mut callback_err: Option<CliError> = None;
        self.ipc.subscribe_events(|ev| {
            if let Err(err) = on_event(&ev) {
                callback_err = Some(err);
                return false;
            }
            count += 1;
            max_events == 0 || count < max_events
        })?;
        if let Some(err) = callback_err {
            return Err(err);
        }
        Ok(())
    }
}
