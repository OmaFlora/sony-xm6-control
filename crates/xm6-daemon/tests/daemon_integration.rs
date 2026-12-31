//! Pruebas de integración del Gate 2 sobre [`DaemonService`] y [`IpcServer`] multiplataforma.
//!
//! Verifican los tres requisitos de estabilidad del daemon compartido en Linux, macOS y Windows:
//! 1. Concurrencia de múltiples clientes IPC compartiendo un único enlace RFCOMM sin colisiones.
//! 2. Reconexión automática con backoff exponencial tras caída inesperada del enlace.
//! 3. Sincronización de eventos espontáneos de Tabla 1 y Tabla 2 hacia la caché y los suscriptores.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use xm6_core::commands::{self, opcode, table2_opcode};
use xm6_core::{
    AdaptiveSensitivity, AutoPowerOffTimeout, DataType, DseeMode, EqPreset, EqState, IpcCommand,
    IpcPayload, MultipointDevice, NoiseControlMode, NoiseControlState, Profile, ProtocolEvent,
    SpeakToChatSensitivity, SpeakToChatState, SpeakToChatTimeout, Xm6Client,
};
use xm6_daemon::{DaemonConfig, DaemonService, IpcClient, IpcServer};
use xm6_transport::{MockHeadsetState, MockTransport};

/// Genera un endpoint IPC único por test (ruta `.sock` en Unix o Named Pipe en Windows).
fn unique_endpoint(name: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    #[cfg(unix)]
    {
        std::env::temp_dir()
            .join(format!("xm6d-test-{name}-{nanos}.sock"))
            .to_string_lossy()
            .into_owned()
    }
    #[cfg(windows)]
    {
        format!(r"\\.\pipe\xm6d-test-{name}-{nanos}")
    }
}

/// Espera hasta 1 segundo haciendo polling a `DaemonInfo` hasta que el worker marque `connected = true`.
fn wait_until_connected(endpoint: &str) {
    for _ in 0..50 {
        if let Ok(mut client) = IpcClient::connect(endpoint) {
            if let Ok(IpcPayload::DaemonInfo(info)) = client.request(IpcCommand::DaemonInfo) {
                if info.connected {
                    return;
                }
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("daemon did not reach connected state in time");
}

/// Gate 2: verifica que 8 clientes IPC concurrentes ejecutan comandos y aplican un perfil sin colisiones.
#[test]
fn gate2_concurrent_cli_clients_share_single_rfcomm_without_collision() {
    let sock = unique_endpoint("concurrency");
    let transport = MockTransport::default();
    let client = Xm6Client::new(transport);
    let config = DaemonConfig {
        target_label: "WH-1000XM6 (Concurrency Test)".into(),
        initial_backoff: Duration::from_millis(30),
        max_backoff: Duration::from_millis(120),
        poll_interval: Duration::from_millis(10),
    };

    let service = DaemonService::start(client, config);
    let server = IpcServer::bind(&sock, service.handle()).unwrap();
    wait_until_connected(&sock);

    // Launch 8 concurrent IPC clients hammering the daemon simultaneously.
    let mut joins = Vec::new();
    for worker_id in 0..8usize {
        let sock_clone = sock.clone();
        joins.push(thread::spawn(move || {
            let mut ipc = IpcClient::connect(&sock_clone).unwrap();
            for iter in 0..5usize {
                match (worker_id + iter) % 5 {
                    0 => {
                        let res = ipc.request(IpcCommand::GetState).unwrap();
                        assert!(matches!(res, IpcPayload::State(_)));
                    }
                    1 => {
                        let nc = NoiseControlState {
                            mode: NoiseControlMode::Ambient,
                            ambient_level: ((worker_id % 10) + 5) as u8,
                            focus_on_voice: iter % 2 == 0,
                            auto_ambient: false,
                            adaptive_sensitivity: AdaptiveSensitivity::Standard,
                        };
                        let res = ipc.request(IpcCommand::SetNoiseControl(nc)).unwrap();
                        assert!(matches!(res, IpcPayload::NoiseControl(_)));
                    }
                    2 => {
                        let res = ipc
                            .request(IpcCommand::SetSpeakToChat(SpeakToChatState {
                                enabled: iter % 2 == 1,
                                sensitivity: SpeakToChatSensitivity::High,
                                timeout: SpeakToChatTimeout::Short,
                            }))
                            .unwrap();
                        assert!(matches!(res, IpcPayload::SpeakToChat(_)));
                    }
                    3 => {
                        let res = ipc
                            .request(IpcCommand::SetAutoPowerOff(
                                AutoPowerOffTimeout::After30Min,
                            ))
                            .unwrap();
                        assert!(matches!(res, IpcPayload::System(_)));
                    }
                    _ => {
                        let res = ipc
                            .request(IpcCommand::SwitchMultipointDevice {
                                address: "AA:BB:CC:DD:EE:FF".into(),
                            })
                            .unwrap();
                        assert!(matches!(res, IpcPayload::Multipoint(_)));
                    }
                }
            }
        }));
    }

    for j in joins {
        j.join().expect("concurrent IPC worker thread panicked");
    }

    // Apply a full validated JSON profile through IPC as well.
    let mut ipc = IpcClient::connect(&sock).unwrap();
    let mut profile = Profile::new("work_call");
    profile.dsee = Some(DseeMode::Off);
    profile.eq = Some(EqState {
        preset: EqPreset::Custom2,
        bands_db: vec![0, 0, 1, 2, 2, 1, 0, 0, -1, -1],
    });
    let applied = ipc.request(IpcCommand::ApplyProfile(profile)).unwrap();
    match applied {
        IpcPayload::State(state) => {
            assert_eq!(state.dsee, Some(DseeMode::Off));
            assert_eq!(state.eq.unwrap().preset, EqPreset::Custom2);
        }
        other => panic!("unexpected ApplyProfile reply: {other:?}"),
    }

    server.stop();
    service.stop();
}

/// Gate 2: simula una caída súbita de RFCOMM y comprueba notificaciones y reconexión automática.
#[test]
fn gate2_auto_reconnect_recovers_after_unexpected_rfcomm_drop() {
    let sock = unique_endpoint("resilience");
    let (transport, controller) = MockTransport::with_controller(MockHeadsetState::default());
    let client = Xm6Client::new(transport);
    let config = DaemonConfig {
        target_label: "WH-1000XM6 (Resilience Test)".into(),
        initial_backoff: Duration::from_millis(30),
        max_backoff: Duration::from_millis(120),
        poll_interval: Duration::from_millis(10),
    };

    let service = DaemonService::start(client, config);
    let server = IpcServer::bind(&sock, service.handle()).unwrap();
    wait_until_connected(&sock);

    // Subscribe to connection lifecycle events over Unix IPC.
    let (ev_tx, ev_rx) = mpsc::channel();
    let sock_sub = sock.clone();
    let sub_thread = thread::spawn(move || {
        let sub_client = IpcClient::connect(&sock_sub).unwrap();
        let _ = sub_client.subscribe_events(|ev| {
            let is_reconnected = matches!(
                ev,
                ProtocolEvent::ConnectionStateChanged {
                    connected: true,
                    ..
                }
            );
            let _ = ev_tx.send(ev);
            !is_reconnected
        });
    });
    thread::sleep(Duration::from_millis(40));

    // Simulate sudden RFCOMM drop while headset is temporarily out of range.
    controller.set_reachable(false);
    controller.force_disconnect();

    let first_ev = ev_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("expected disconnect notification");
    assert!(matches!(
        first_ev,
        ProtocolEvent::ConnectionStateChanged {
            connected: false,
            ..
        }
    ));

    // Bring headset back into range and verify automatic backoff recovery.
    thread::sleep(Duration::from_millis(80));
    controller.set_reachable(true);

    let second_ev = ev_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("expected reconnect notification");
    assert!(matches!(
        second_ev,
        ProtocolEvent::ConnectionStateChanged {
            connected: true,
            ..
        }
    ));
    let _ = sub_thread.join();

    // Verify reconnect counter incremented and commands work again.
    let mut ipc = IpcClient::connect(&sock).unwrap();
    match ipc.request(IpcCommand::DaemonInfo).unwrap() {
        IpcPayload::DaemonInfo(info) => {
            assert!(info.connected);
            assert!(info.reconnect_count >= 1);
        }
        other => panic!("unexpected DaemonInfo reply: {other:?}"),
    }
    assert!(matches!(
        ipc.request(IpcCommand::SetDsee(DseeMode::Off)).unwrap(),
        IpcPayload::Dsee(DseeMode::Off)
    ));

    server.stop();
    service.stop();
}

/// Gate 2: verifica que notificaciones remotas (Tabla 1 y Tabla 2) actualizan la caché y a suscriptores.
#[test]
fn gate2_remote_headset_notifications_sync_live_cache_and_subscribers() {
    let sock = unique_endpoint("events");
    let (transport, controller) = MockTransport::with_controller(MockHeadsetState::default());
    let client = Xm6Client::new(transport);
    let config = DaemonConfig {
        target_label: "WH-1000XM6 (Event Sync Test)".into(),
        initial_backoff: Duration::from_millis(30),
        max_backoff: Duration::from_millis(100),
        poll_interval: Duration::from_millis(10),
    };

    let service = DaemonService::start(client, config);
    let server = IpcServer::bind(&sock, service.handle()).unwrap();
    wait_until_connected(&sock);

    let (ev_tx, ev_rx) = mpsc::channel();
    let sock_sub = sock.clone();
    let sub_thread = thread::spawn(move || {
        let sub_client = IpcClient::connect(&sock_sub).unwrap();
        let mut received = 0usize;
        let _ = sub_client.subscribe_events(|ev| {
            let _ = ev_tx.send(ev);
            received += 1;
            received < 3
        });
    });
    thread::sleep(Duration::from_millis(40));

    // Inject 3 unsolicited remote events (Table 1 battery, Table 1 Speak-to-Chat, Table 2 Multipoint).
    controller.push_notification(
        DataType::DataMdr,
        vec![opcode::BATTERY_NTFY_STATUS, 0x00, 61, 0x01],
    );
    controller.push_notification(
        DataType::DataMdr,
        vec![opcode::SYSTEM_NTFY_PARAM, 0x0C, 0x00, 0x01],
    );
    let updated_hosts = vec![MultipointDevice {
        address: "AA:BB:CC:DD:EE:FF".into(),
        name: "Android Phone".into(),
        connected: true,
        active_playback: true,
    }];
    controller.push_notification(
        DataType::DataMdrNo2,
        commands::encode_multipoint_devices_payload(
            table2_opcode::MULTIPOINT_NTFY_DEVICES,
            &updated_hosts,
        ),
    );

    let e1 = ev_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let e2 = ev_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let e3 = ev_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let _ = sub_thread.join();

    assert!(matches!(e1, ProtocolEvent::Battery(b) if b.level == 61 && b.charging));
    assert_eq!(e2, ProtocolEvent::SpeakToChatEnabled(true));
    assert_eq!(e3, ProtocolEvent::MultipointDevices(updated_hosts.clone()));

    // Verify daemon live cache reflects all 3 remote updates without re-querying RFCOMM.
    let mut ipc = IpcClient::connect(&sock).unwrap();
    match ipc.request(IpcCommand::GetState).unwrap() {
        IpcPayload::State(state) => {
            assert_eq!(state.battery.unwrap().level, 61);
            assert!(state.battery.unwrap().charging);
            assert!(state.speak_to_chat.unwrap().enabled);
            assert_eq!(state.multipoint.unwrap().devices, updated_hosts);
        }
        other => panic!("unexpected GetState reply: {other:?}"),
    }

    server.stop();
    service.stop();
}

/// Verifica en Unix que una segunda instancia de `xm6d` no roba ni borra el socket de una activa.
#[cfg(unix)]
#[test]
fn rejects_binding_over_active_unix_daemon_socket() {
    let sock = unique_endpoint("duplicate");
    let client1 = Xm6Client::new(MockTransport::default());
    let service1 = DaemonService::start(client1, DaemonConfig::default());
    let server1 = IpcServer::bind(&sock, service1.handle()).unwrap();

    let client2 = Xm6Client::new(MockTransport::default());
    let service2 = DaemonService::start(client2, DaemonConfig::default());
    let err = IpcServer::bind(&sock, service2.handle())
        .err()
        .expect("se esperaba AddrInUse al enlazar un socket ya activo");
    assert_eq!(err.kind(), std::io::ErrorKind::AddrInUse);

    service2.stop();
    server1.stop();
    service1.stop();
}
