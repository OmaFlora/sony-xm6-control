//! Servicio en segundo plano del daemon `xm6d`: hilo worker único, caché y reconexión.
//!
//! Mantiene la propiedad exclusiva de [`xm6_core::Xm6Client`] dentro de un solo hilo (`run_worker`),
//! garantizando acceso estrictamente secuencial al socket RFCOMM aunque decenas de clientes
//! IPC envíen peticiones en paralelo mediante [`crate::DaemonHandle`].
//!
//! También aplica los eventos entrantes del auricular sobre `cached_state`, los difunde a
//! todos los suscriptores activos (`subscribers`) y reintenta la conexión con backoff
//! exponencial ante caídas de enlace.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use xm6_core::{
    BluetoothTransport, DaemonInfo, DeviceInfo, DeviceState, IpcCommand, IpcErrorBody, IpcPayload,
    IpcResult, MultipointState, ProtocolEvent, SystemSettings, TransportError, Xm6Client, Xm6Error,
    IPC_PROTOCOL_VERSION,
};

/// Espera mínima permitida para el backoff inicial (evita bucles ocupados si se pasa `0 ms`).
const MIN_BACKOFF: Duration = Duration::from_millis(10);

/// Parámetros de ajuste para el worker compartido del daemon y su bucle de reconexión.
#[derive(Debug, Clone)]
pub struct DaemonConfig {
    /// Etiqueta descriptiva del dispositivo objetivo (MAC Bluetooth o nombre simulado).
    pub target_label: String,
    /// Tiempo de espera inicial antes del primer reintento de reconexión tras fallo.
    pub initial_backoff: Duration,
    /// Tope máximo que puede alcanzar el backoff exponencial.
    pub max_backoff: Duration,
    /// Cadencia de sondeo del canal de comandos y de notificaciones RFCOMM.
    pub poll_interval: Duration,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            target_label: "WH-1000XM6".to_string(),
            initial_backoff: Duration::from_millis(500),
            max_backoff: Duration::from_secs(5),
            poll_interval: Duration::from_millis(30),
        }
    }
}

/// Mensajes internos enviados desde [`DaemonHandle`] hacia el hilo worker `run_worker`.
enum WorkerMsg {
    /// Comando IPC a ejecutar con su canal de respuesta de un solo uso.
    Command {
        command: IpcCommand,
        reply: Sender<IpcResult>,
    },
    /// Registro de un nuevo suscriptor interesado en el flujo de [`ProtocolEvent`].
    Subscribe { tx: Sender<ProtocolEvent> },
    /// Orden explícita de cierre limpio del hilo worker.
    Shutdown,
}

/// Manejador clonable y thread-safe para comunicarse con el hilo worker único del daemon.
#[derive(Clone)]
pub struct DaemonHandle {
    tx: Sender<WorkerMsg>,
    shutdown_flag: Arc<AtomicBool>,
}

impl DaemonHandle {
    /// Envía un [`IpcCommand`] al worker y bloquea hasta recibir su [`IpcResult`].
    ///
    /// Si el comando es [`IpcCommand::Shutdown`], marca `shutdown_flag` para coordinar
    /// la detención del servidor IPC.
    pub fn execute(&self, command: IpcCommand) -> IpcResult {
        let is_shutdown = matches!(command, IpcCommand::Shutdown);
        let (reply_tx, reply_rx) = mpsc::channel();
        if self
            .tx
            .send(WorkerMsg::Command {
                command,
                reply: reply_tx,
            })
            .is_err()
        {
            return IpcResult::Err {
                error: IpcErrorBody {
                    code: "daemon_stopped".into(),
                    message: "xm6d worker is no longer running".into(),
                },
            };
        }
        let res = reply_rx.recv().unwrap_or_else(|_| IpcResult::Err {
            error: IpcErrorBody {
                code: "daemon_stopped".into(),
                message: "xm6d worker closed reply channel".into(),
            },
        });
        if is_shutdown {
            self.shutdown_flag.store(true, Ordering::SeqCst);
        }
        res
    }

    /// Registra un nuevo suscriptor y devuelve el receptor de [`ProtocolEvent`] en vivo.
    pub fn subscribe(&self) -> Receiver<ProtocolEvent> {
        let (ev_tx, ev_rx) = mpsc::channel();
        let _ = self.tx.send(WorkerMsg::Subscribe { tx: ev_tx });
        ev_rx
    }

    /// Indica si se ha solicitado el apagado del daemon.
    pub fn is_shutting_down(&self) -> bool {
        self.shutdown_flag.load(Ordering::SeqCst)
    }

    /// Activa la bandera de apagado y notifica al hilo worker para finalizar limpiamente.
    pub fn request_shutdown(&self) {
        self.shutdown_flag.store(true, Ordering::SeqCst);
        let _ = self.tx.send(WorkerMsg::Shutdown);
    }
}

/// Servicio del daemon en ejecución, dueño del hilo worker y del [`Xm6Client`] exclusivo.
pub struct DaemonService {
    handle: DaemonHandle,
    worker: Option<JoinHandle<()>>,
}

impl DaemonService {
    /// Arranca el hilo worker tomando propiedad del `client` y devuelve el servicio activo.
    pub fn start<T: BluetoothTransport + 'static>(
        client: Xm6Client<T>,
        config: DaemonConfig,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let shutdown_flag = Arc::new(AtomicBool::new(false));
        let flag_clone = Arc::clone(&shutdown_flag);

        let worker = thread::spawn(move || {
            run_worker(client, config, rx, flag_clone);
        });

        Self {
            handle: DaemonHandle { tx, shutdown_flag },
            worker: Some(worker),
        }
    }

    /// Devuelve un [`DaemonHandle`] clonable para despachar comandos o suscribirse a eventos.
    pub fn handle(&self) -> DaemonHandle {
        self.handle.clone()
    }

    /// Solicita el apagado y espera a que el hilo worker cierre la conexión y termine.
    pub fn stop(mut self) {
        self.shutdown_inner();
    }

    /// Lógica común de parada invocada por [`Self::stop`] y [`Drop::drop`].
    fn shutdown_inner(&mut self) {
        self.handle.request_shutdown();
        if let Some(join) = self.worker.take() {
            let _ = join.join();
        }
    }
}

impl Drop for DaemonService {
    fn drop(&mut self) {
        self.shutdown_inner();
    }
}

/// Estado interno mutable que vive exclusivamente dentro del hilo worker.
struct WorkerState<T: BluetoothTransport> {
    client: Xm6Client<T>,
    config: DaemonConfig,
    connected: bool,
    has_connected_once: bool,
    reconnect_count: u64,
    current_backoff: Duration,
    next_connect_attempt: Instant,
    device_info: DeviceInfo,
    cached_state: DeviceState,
    subscribers: Vec<Sender<ProtocolEvent>>,
}

impl<T: BluetoothTransport> WorkerState<T> {
    /// Inicializa el estado del worker normalizando los parámetros de backoff (`>= 10 ms` y `max >= initial`).
    fn new(client: Xm6Client<T>, mut config: DaemonConfig) -> Self {
        config.initial_backoff = config.initial_backoff.max(MIN_BACKOFF);
        config.max_backoff = config.max_backoff.max(config.initial_backoff);
        let initial_backoff = config.initial_backoff;
        Self {
            client,
            config,
            connected: false,
            has_connected_once: false,
            reconnect_count: 0,
            current_backoff: initial_backoff,
            next_connect_attempt: Instant::now(),
            device_info: DeviceInfo::default(),
            cached_state: DeviceState::default(),
            subscribers: Vec::new(),
        }
    }

    /// Actualiza parcialmente `cached_state.system` partiendo de [`SystemSettings::empty`] si aún es `None`.
    fn update_system(&mut self, mutate: impl FnOnce(&mut SystemSettings)) -> SystemSettings {
        let mut sys = self.cached_state.system.unwrap_or_else(SystemSettings::empty);
        mutate(&mut sys);
        self.cached_state.system = Some(sys);
        sys
    }

    /// Actualiza parcialmente `cached_state.multipoint` conservando el resto de campos ya conocidos.
    fn update_multipoint(&mut self, mutate: impl FnOnce(&mut MultipointState)) -> MultipointState {
        let mut mp = self.cached_state.multipoint.clone().unwrap_or_default();
        mutate(&mut mp);
        self.cached_state.multipoint = Some(mp.clone());
        mp
    }

    /// Aplica un evento a la caché en memoria y lo reenvía a los suscriptores activos, podando los cerrados.
    fn broadcast(&mut self, event: ProtocolEvent) {
        self.apply_event_to_cache(&event);
        self.subscribers.retain(|sub| sub.send(event.clone()).is_ok());
    }

    /// Fusiona el contenido de un [`ProtocolEvent`] entrante dentro de `cached_state`.
    fn apply_event_to_cache(&mut self, event: &ProtocolEvent) {
        match event {
            ProtocolEvent::Battery(b) => self.cached_state.battery = Some(*b),
            ProtocolEvent::NoiseControl(nc) => self.cached_state.noise_control = Some(*nc),
            ProtocolEvent::Eq(eq) => self.cached_state.eq = Some(eq.clone()),
            ProtocolEvent::Dsee(mode) => self.cached_state.dsee = Some(*mode),
            ProtocolEvent::SpeakToChatEnabled(en) => {
                let mut stc = self.cached_state.speak_to_chat.unwrap_or_default();
                stc.enabled = *en;
                self.cached_state.speak_to_chat = Some(stc);
            }
            ProtocolEvent::SpeakToChatConfig {
                sensitivity,
                timeout,
            } => {
                let mut stc = self.cached_state.speak_to_chat.unwrap_or_default();
                stc.sensitivity = *sensitivity;
                stc.timeout = *timeout;
                self.cached_state.speak_to_chat = Some(stc);
            }
            ProtocolEvent::PauseWhenTakenOff(en) => {
                self.update_system(|sys| sys.pause_when_taken_off = Some(*en));
            }
            ProtocolEvent::AutoPowerOff(apo) => {
                self.update_system(|sys| sys.auto_power_off = Some(*apo));
            }
            ProtocolEvent::TouchPanel(en) => {
                self.update_system(|sys| sys.touch_panel_enabled = Some(*en));
            }
            ProtocolEvent::Sidetone(en) => {
                self.update_system(|sys| sys.sidetone_enabled = Some(*en));
            }
            ProtocolEvent::MultipointEnabled(en) => {
                self.update_multipoint(|mp| mp.enabled = Some(*en));
            }
            ProtocolEvent::MultipointDevices(devs) => {
                self.update_multipoint(|mp| mp.devices = devs.clone());
            }
            ProtocolEvent::ConnectionStateChanged { .. } | ProtocolEvent::Unknown { .. } => {}
        }
    }

    /// Vacía los eventos asíncronos intercalados en el cliente y los difunde a caché y suscriptores.
    fn drain_queued_events(&mut self) {
        for ev in self.client.take_queued_events() {
            self.broadcast(ev);
        }
    }

    /// Marca el enlace como desconectado, programa el siguiente reintento y notifica a los suscriptores.
    fn mark_disconnected(&mut self, reason: String) {
        let was_connected = self.connected;
        self.connected = false;
        let _ = self.client.disconnect();
        self.next_connect_attempt = Instant::now() + self.current_backoff;
        if was_connected {
            self.broadcast(ProtocolEvent::ConnectionStateChanged {
                connected: false,
                reason: Some(reason),
            });
        }
    }

    /// Intenta conectar e inicializar el auricular si estamos desconectados y venció el temporizador de backoff.
    fn try_connect_if_due(&mut self) {
        if self.connected || Instant::now() < self.next_connect_attempt {
            return;
        }
        match self.client.connect_and_init() {
            Ok(info) => {
                if self.has_connected_once {
                    self.reconnect_count += 1;
                }
                self.has_connected_once = true;
                self.connected = true;
                self.current_backoff = self.config.initial_backoff;
                self.device_info = info.clone();
                self.cached_state = self.client.fetch_full_state(info);
                self.drain_queued_events();
                self.broadcast(ProtocolEvent::ConnectionStateChanged {
                    connected: true,
                    reason: None,
                });
            }
            Err(_) => {
                self.next_connect_attempt = Instant::now() + self.current_backoff;
                self.current_backoff = self
                    .current_backoff
                    .saturating_mul(2)
                    .min(self.config.max_backoff);
            }
        }
    }

    /// Sondea brevemente (5 ms) notificaciones espontáneas del auricular y detecta caídas del enlace.
    fn poll_remote_events(&mut self) {
        if !self.connected {
            return;
        }
        match self.client.poll_event(Duration::from_millis(5)) {
            Ok(Some(ev)) => self.broadcast(ev),
            Ok(None) => {}
            Err(err) if is_link_error(&err) => self.mark_disconnected(err.to_string()),
            Err(_) => {}
        }
    }

    /// Procesa un [`IpcCommand`] devolviendo `(resultado, debe_detener_worker)`.
    ///
    /// Los comandos administrativos o de caché (`Ping`, `DaemonInfo`, `GetState`, `Shutdown`,
    /// `SubscribeEvents`) se atienden de inmediato incluso sin conexión RFCOMM activa.
    fn handle_command(
        &mut self,
        command: IpcCommand,
        shutdown_flag: &AtomicBool,
    ) -> (IpcResult, bool) {
        // Commands served immediately without needing an active RFCOMM link.
        match command {
            IpcCommand::Ping => return (IpcResult::Ok { data: IpcPayload::Pong }, false),
            IpcCommand::DaemonInfo => {
                return (
                    IpcResult::Ok {
                        data: IpcPayload::DaemonInfo(DaemonInfo {
                            ipc_version: IPC_PROTOCOL_VERSION,
                            daemon_version: env!("CARGO_PKG_VERSION").to_string(),
                            connected: self.connected,
                            target_label: self.config.target_label.clone(),
                            reconnect_count: self.reconnect_count,
                        }),
                    },
                    false,
                );
            }
            IpcCommand::GetState => {
                return (
                    IpcResult::Ok {
                        data: IpcPayload::State(self.cached_state.clone()),
                    },
                    false,
                );
            }
            IpcCommand::Shutdown => {
                shutdown_flag.store(true, Ordering::SeqCst);
                return (
                    IpcResult::Ok {
                        data: IpcPayload::ShuttingDown,
                    },
                    true,
                );
            }
            IpcCommand::SubscribeEvents => {
                return (
                    IpcResult::Ok {
                        data: IpcPayload::Subscribed,
                    },
                    false,
                );
            }
            _ => {}
        }

        if !self.connected {
            self.next_connect_attempt = Instant::now();
            self.try_connect_if_due();
            if !self.connected {
                return (
                    IpcResult::Err {
                        error: IpcErrorBody {
                            code: "not_connected".into(),
                            message:
                                "headset is currently disconnected; daemon is retrying in background"
                                    .into(),
                        },
                    },
                    false,
                );
            }
        }

        let outcome = self.execute_connected_command(command);
        self.drain_queued_events();

        match outcome {
            Ok(data) => (IpcResult::Ok { data }, false),
            Err(err) => {
                if is_link_error(&err) {
                    self.mark_disconnected(err.to_string());
                }
                (
                    IpcResult::Err {
                        error: IpcErrorBody {
                            code: error_code(&err).into(),
                            message: err.to_string(),
                        },
                    },
                    false,
                )
            }
        }
    }

    /// Ejecuta un comando que requiere enlace RFCOMM activo y actualiza `cached_state` con la respuesta.
    fn execute_connected_command(&mut self, command: IpcCommand) -> Result<IpcPayload, Xm6Error> {
        match command {
            IpcCommand::RefreshState => {
                let state = self.client.fetch_full_state(self.device_info.clone());
                self.cached_state = state.clone();
                Ok(IpcPayload::State(state))
            }
            IpcCommand::SetNoiseControl(nc) => self.client.set_noise_control(nc).map(|updated| {
                self.cached_state.noise_control = Some(updated);
                IpcPayload::NoiseControl(updated)
            }),
            IpcCommand::SetEqPreset(preset) => self.client.set_eq_preset(preset).map(|updated| {
                self.cached_state.eq = Some(updated.clone());
                IpcPayload::Eq(updated)
            }),
            IpcCommand::SetEqBands { preset, bands_db } => {
                self.client.set_eq_bands(preset, &bands_db).map(|updated| {
                    self.cached_state.eq = Some(updated.clone());
                    IpcPayload::Eq(updated)
                })
            }
            IpcCommand::SetDsee(mode) => self.client.set_dsee(mode).map(|updated| {
                self.cached_state.dsee = Some(updated);
                IpcPayload::Dsee(updated)
            }),
            IpcCommand::SetSpeakToChat(stc) => self.client.set_speak_to_chat(stc).map(|updated| {
                self.cached_state.speak_to_chat = Some(updated);
                IpcPayload::SpeakToChat(updated)
            }),
            IpcCommand::SetPauseWhenTakenOff(en) => self
                .client
                .set_pause_when_taken_off(en)
                .map(|v| IpcPayload::System(self.update_system(|s| s.pause_when_taken_off = Some(v)))),
            IpcCommand::SetAutoPowerOff(apo) => self
                .client
                .set_auto_power_off(apo)
                .map(|v| IpcPayload::System(self.update_system(|s| s.auto_power_off = Some(v)))),
            IpcCommand::SetTouchPanel(en) => self
                .client
                .set_touch_panel(en)
                .map(|v| IpcPayload::System(self.update_system(|s| s.touch_panel_enabled = Some(v)))),
            IpcCommand::SetSidetone(en) => self
                .client
                .set_sidetone(en)
                .map(|v| IpcPayload::System(self.update_system(|s| s.sidetone_enabled = Some(v)))),
            IpcCommand::SetMultipointEnabled(en) => self
                .client
                .set_multipoint_enabled(en)
                .map(|v| IpcPayload::Multipoint(self.update_multipoint(|m| m.enabled = Some(v)))),
            IpcCommand::SwitchMultipointDevice { address } => self
                .client
                .switch_multipoint_device(&address)
                .map(|devs| IpcPayload::Multipoint(self.update_multipoint(|m| m.devices = devs))),
            IpcCommand::DisconnectMultipointDevice { address } => self
                .client
                .disconnect_multipoint_device(&address)
                .map(|devs| IpcPayload::Multipoint(self.update_multipoint(|m| m.devices = devs))),
            IpcCommand::ApplyProfile(profile) => self
                .client
                .apply_profile(&profile, self.device_info.clone())
                .map(|state| {
                    self.cached_state = state.clone();
                    IpcPayload::State(state)
                }),
            IpcCommand::Ping
            | IpcCommand::DaemonInfo
            | IpcCommand::GetState
            | IpcCommand::SubscribeEvents
            | IpcCommand::Shutdown => unreachable!(),
        }
    }
}

/// Bucle principal del hilo worker: reconexión, lectura de eventos RFCOMM y despacho de mensajes `mpsc`.
fn run_worker<T: BluetoothTransport>(
    client: Xm6Client<T>,
    config: DaemonConfig,
    rx: Receiver<WorkerMsg>,
    shutdown_flag: Arc<AtomicBool>,
) {
    let mut state = WorkerState::new(client, config);
    state.try_connect_if_due();

    while !shutdown_flag.load(Ordering::SeqCst) {
        state.try_connect_if_due();
        state.poll_remote_events();

        match rx.recv_timeout(state.config.poll_interval) {
            Ok(WorkerMsg::Command { command, reply }) => {
                let (res, should_stop) = state.handle_command(command, &shutdown_flag);
                let _ = reply.send(res);
                if should_stop {
                    break;
                }
            }
            Ok(WorkerMsg::Subscribe { tx }) => {
                state.subscribers.push(tx);
            }
            Ok(WorkerMsg::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }

    let _ = state.client.disconnect();
}

/// Determina si un [`Xm6Error`] indica caída o pérdida del enlace RFCOMM (dispara reconexión).
fn is_link_error(err: &Xm6Error) -> bool {
    matches!(
        err,
        Xm6Error::Transport(
            TransportError::Disconnected
                | TransportError::NotConnected
                | TransportError::Io(_)
                | TransportError::ConnectionFailed(_)
        )
    )
}

/// Traduce un [`Xm6Error`] al código de error estable en `snake_case` del contrato IPC v1.
fn error_code(err: &Xm6Error) -> &'static str {
    match err {
        Xm6Error::InvalidParameter(_) => "invalid_parameter",
        Xm6Error::DeviceRejected(_) => "device_rejected",
        Xm6Error::Timeout(_) | Xm6Error::Transport(TransportError::Timeout) => "timeout",
        Xm6Error::Transport(TransportError::NotConnected | TransportError::Disconnected) => {
            "not_connected"
        }
        _ => "protocol_error",
    }
}
