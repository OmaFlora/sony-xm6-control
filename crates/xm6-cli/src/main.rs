//! Punto de entrada de la herramienta de línea de comandos `xm6`.
//!
//! Orquesta el flujo de ejecución en cuatro etapas:
//! 1. Comandos sin conexión (`try_run_offline`): `scan` y operaciones locales de `profile`.
//! 2. Administración del daemon (`run_daemon_admin`): `daemon ping | info | shutdown`.
//! 3. Selección del backend ([`DirectBackend`] por RFCOMM/mock o [`DaemonBackend`] por IPC v1).
//! 4. Streaming `monitor` o despacho de comandos síncronos (`dispatch_command`).

/// Abstracción unificada de ejecución para modo directo RFCOMM y modo daemon IPC v1.
mod backend;
/// Definición de argumentos `clap` y helpers de conversión a tipos de dominio.
mod cli;
/// Errores tipados y códigos de salida diferenciados para scripts.
mod error;
/// Formateadores de salida legible para terminal y JSON estructurado.
mod output;

use backend::{CommandBackend, DaemonBackend, DirectBackend};
use clap::Parser;
use cli::{
    merge_stc, parse_preset_or_err, profile_from_state, Cli, Commands, DaemonAction, DseeAction,
    EqAction, MultipointAction, ProfileAction, SpeakToChatAction, SystemAction,
};
use error::{CliError, CliResult};
use std::process::ExitCode;
use xm6_core::{DseeMode, IpcCommand, IpcPayload, ProfileStore};
use xm6_daemon::{default_ipc_endpoint, IpcClient};
use xm6_transport::{discover_devices, MockTransport};

/// Punto de entrada del binario `xm6`; analiza argumentos y devuelve un [`ExitCode`] tipado.
fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Error: {err}");
            err.exit_code()
        }
    }
}

/// Ejecuta el ciclo principal de la CLI resolviendo si el comando corre offline, sobre `xm6d` o directo.
fn run(cli: Cli) -> CliResult<()> {
    let store = ProfileStore::new(
        cli.profiles_dir
            .clone()
            .unwrap_or_else(ProfileStore::default_dir),
    );

    if let Some(res) = try_run_offline(&cli, &store) {
        return res;
    }

    if let Commands::Daemon { action } = &cli.command {
        let endpoint = cli.socket.clone().unwrap_or_else(default_ipc_endpoint);
        return run_daemon_admin(action, &endpoint, cli.json);
    }

    let mut backend: Box<dyn CommandBackend> = if cli.daemon || cli.socket.is_some() {
        let endpoint = cli.socket.clone().unwrap_or_else(default_ipc_endpoint);
        Box::new(DaemonBackend::connect(&endpoint)?)
    } else {
        Box::new(DirectBackend::connect(&cli)?)
    };

    if let Commands::Monitor { max_events } = cli.command {
        let json_mode = cli.json;
        return backend.monitor(max_events, json_mode, &mut |ev| {
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string(ev).map_err(|e| CliError::Protocol(e.to_string()))?
                );
            } else {
                println!("Evento: {ev:?}");
            }
            Ok(())
        });
    }

    dispatch_command(&cli, &store, &mut backend)
}

/// Atiende los comandos que no requieren conexión activa RFCOMM ni comunicación con `xm6d`.
///
/// Devuelve `Some(CliResult)` si el comando fue ejecutado localmente (`scan`, `profile list/delete/export/import`)
/// o `None` si necesita un backend conectado.
fn try_run_offline(cli: &Cli, store: &ProfileStore) -> Option<CliResult<()>> {
    match &cli.command {
        Commands::Scan => Some((|| {
            let devices = if cli.mock {
                vec![MockTransport::simulated_device_info()]
            } else {
                discover_devices()?
            };
            output::print_scan(&devices, cli.json)
        })()),
        Commands::Profile {
            action: ProfileAction::List,
        } => Some((|| {
            let profiles = store.list()?;
            if cli.json {
                return output::print_json(&profiles);
            }
            if profiles.is_empty() {
                println!("No hay perfiles guardados en {}.", store.root().display());
            } else {
                for p in profiles {
                    let desc = p
                        .description
                        .as_deref()
                        .map(|d| format!(" ({d})"))
                        .unwrap_or_default();
                    println!("- {}{desc}", p.name);
                }
            }
            Ok(())
        })()),
        Commands::Profile {
            action: ProfileAction::Delete { name },
        } => Some((|| {
            store.delete(name)?;
            println!("Perfil '{name}' eliminado.");
            Ok(())
        })()),
        Commands::Profile {
            action: ProfileAction::Export { name, file },
        } => Some((|| {
            store.export_to(name, file)?;
            println!("Perfil '{name}' exportado a {}.", file.display());
            Ok(())
        })()),
        Commands::Profile {
            action: ProfileAction::Import { file },
        } => Some((|| {
            let profile = store.import_from(file)?;
            if cli.json {
                output::print_json(&profile)
            } else {
                println!("Perfil '{}' importado y validado.", profile.name);
                Ok(())
            }
        })()),
        _ => None,
    }
}

/// Ejecuta los subcomandos administrativos sobre `xm6d` (`ping`, `info` y `shutdown`).
fn run_daemon_admin(action: &DaemonAction, endpoint: &str, json: bool) -> CliResult<()> {
    let mut ipc = IpcClient::connect(endpoint)?;
    match action {
        DaemonAction::Ping => {
            let res = ipc.request(IpcCommand::Ping)?;
            if json {
                output::print_json(&res)
            } else {
                println!("xm6d OK (pong)");
                Ok(())
            }
        }
        DaemonAction::Info => {
            let res = ipc.request(IpcCommand::DaemonInfo)?;
            if json {
                return output::print_json(&res);
            }
            if let IpcPayload::DaemonInfo(info) = res {
                println!("IPC versión  : v{}", info.ipc_version);
                println!("Daemon       : xm6d {}", info.daemon_version);
                println!("Objetivo     : {}", info.target_label);
                println!("Conectado    : {}", if info.connected { "Sí" } else { "No" });
                println!("Reconexiones : {}", info.reconnect_count);
                Ok(())
            } else {
                Err(CliError::Protocol(format!(
                    "respuesta inesperada de xm6d: {res:?}"
                )))
            }
        }
        DaemonAction::Shutdown => {
            let _ = ipc.request(IpcCommand::Shutdown)?;
            println!("Señal de apagado enviada a xm6d.");
            Ok(())
        }
    }
}

/// Despacha cualquier comando conectado (status, ANC, EQ, DSEE, Speak-to-Chat, sistema,
/// Multipoint y `profile save`/`apply`) contra el [`CommandBackend`] activo e imprime su resultado.
fn dispatch_command(
    cli: &Cli,
    store: &ProfileStore,
    backend: &mut Box<dyn CommandBackend>,
) -> CliResult<()> {
    match &cli.command {
        Commands::Status { refresh } => {
            let state = backend.get_state(*refresh)?;
            output::print_status(&state, cli.json)
        }
        Commands::Anc(args) => {
            let updated = backend.set_noise_control(args.to_state())?;
            output::print_noise_control(&updated, cli.json)
        }
        Commands::Eq { action } => match action {
            EqAction::Get => {
                let (eq, cap) = backend.get_eq()?;
                output::print_eq(&eq, cap, cli.json)
            }
            EqAction::Preset { name } => {
                let updated = backend.set_eq_preset(parse_preset_or_err(name)?)?;
                output::print_eq(&updated, None, cli.json)
            }
            EqAction::Set { preset, bands } => {
                let parsed = parse_preset_or_err(preset)?;
                let arr: [i8; 10] = bands.clone().try_into().map_err(|_| {
                    CliError::InvalidInput(
                        "se requieren exactamente 10 bandas para el WH-1000XM6".into(),
                    )
                })?;
                let updated = backend.set_eq_bands(parsed, &arr)?;
                output::print_eq(&updated, None, cli.json)
            }
        },
        Commands::Dsee { action } => {
            let mode = match action {
                DseeAction::Get => backend.get_dsee()?,
                DseeAction::On => backend.set_dsee(DseeMode::Auto)?,
                DseeAction::Off => backend.set_dsee(DseeMode::Off)?,
            };
            output::print_dsee(mode, cli.json)
        }
        Commands::SpeakToChat { action } => match action {
            SpeakToChatAction::Get => {
                let stc = backend.get_speak_to_chat()?;
                output::print_stc(&stc, cli.json)
            }
            SpeakToChatAction::Set {
                enable,
                disable,
                sensitivity,
                timeout,
            } => {
                let current = backend.get_speak_to_chat().unwrap_or_default();
                let desired = merge_stc(current, *enable, *disable, *sensitivity, *timeout)?;
                let updated = backend.set_speak_to_chat(desired)?;
                output::print_stc(&updated, cli.json)
            }
        },
        Commands::System { action } => {
            let sys = match action {
                SystemAction::Get => backend.get_system()?,
                SystemAction::WearPause { state } => {
                    backend.set_pause_when_taken_off(state.as_bool())?
                }
                SystemAction::AutoOff { timeout } => {
                    backend.set_auto_power_off((*timeout).into())?
                }
                SystemAction::Touch { state } => backend.set_touch_panel(state.as_bool())?,
                SystemAction::Sidetone { state } => backend.set_sidetone(state.as_bool())?,
            };
            output::print_system(&sys, cli.json)
        }
        Commands::Multipoint { action } => {
            let mp = match action {
                MultipointAction::Status => backend.get_multipoint()?,
                MultipointAction::Enable => backend.set_multipoint_enabled(true)?,
                MultipointAction::Disable => backend.set_multipoint_enabled(false)?,
                MultipointAction::Switch { address } => backend.switch_multipoint(address)?,
                MultipointAction::Disconnect { address } => {
                    backend.disconnect_multipoint(address)?
                }
            };
            output::print_multipoint(&mp, cli.json)
        }
        Commands::Profile { action } => match action {
            ProfileAction::Save { name, description } => {
                let state = backend.get_state(true)?;
                let profile = profile_from_state(name, description.clone(), &state);
                let path = store.save(&profile)?;
                if cli.json {
                    output::print_json(&profile)
                } else {
                    println!("Perfil '{}' guardado en {}.", profile.name, path.display());
                    Ok(())
                }
            }
            ProfileAction::Apply { name } => {
                let profile = store.load(name)?;
                let state = backend.apply_profile(profile)?;
                output::print_status(&state, cli.json)
            }
            _ => unreachable!(),
        },
        Commands::Monitor { .. } => unreachable!("handled in run"),
        Commands::Scan | Commands::Daemon { .. } => unreachable!(),
    }
}
