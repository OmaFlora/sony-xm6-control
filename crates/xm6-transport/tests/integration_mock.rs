//! Pruebas de integración extremo a extremo de [`Xm6Client`] contra [`MockTransport`].
//!
//! Valida el ciclo de vida completo MDR v2 (handshake, batería, ANC/Auto Ambient, EQ de 10 bandas,
//! DSEE, Speak-to-Chat, ajustes de sistema, Multipoint Tabla 2, perfiles JSON y eventos intercalados).

use std::time::Duration;
use xm6_core::commands::{opcode, subtype};
use xm6_core::{
    AdaptiveSensitivity, AutoPowerOffTimeout, DseeMode, EqPreset, EqState, NoiseControlMode,
    NoiseControlState, Profile, ProtocolEvent, SpeakToChatSensitivity, SpeakToChatState,
    SpeakToChatTimeout, SystemSettings, Xm6Client,
};
use xm6_transport::MockTransport;

/// Recorre todas las operaciones de Fase 1 y Fase 2 de `Xm6Client` frente al simulador en memoria.
#[test]
fn full_xm6_client_lifecycle_against_mock() {
    let transport = MockTransport::default();
    let mut client = Xm6Client::new(transport);

    // 1. Handshake & Device Info
    let info = client.connect_and_init().unwrap();
    assert_eq!(info.model_name.as_deref(), Some("WH-1000XM6"));
    assert_eq!(info.protocol_version.as_deref(), Some("2.0"));
    assert!(info.firmware_version.is_some());

    // 2. Battery
    let battery = client.get_battery().unwrap();
    assert_eq!(battery.level, 84);
    assert!(!battery.charging);

    // 3. Noise Control (Ambient with XM6 Auto Ambient & Voice Focus -> Off -> ANC)
    let ambient = NoiseControlState {
        mode: NoiseControlMode::Ambient,
        ambient_level: 16,
        focus_on_voice: true,
        auto_ambient: true,
        adaptive_sensitivity: AdaptiveSensitivity::High,
    };
    let applied_ambient = client.set_noise_control(ambient).unwrap();
    assert_eq!(applied_ambient, ambient);

    let off = NoiseControlState {
        mode: NoiseControlMode::Off,
        ambient_level: 0,
        focus_on_voice: false,
        auto_ambient: false,
        adaptive_sensitivity: AdaptiveSensitivity::Standard,
    };
    assert_eq!(
        client.set_noise_control(off).unwrap().mode,
        NoiseControlMode::Off
    );

    let invalid = NoiseControlState {
        mode: NoiseControlMode::Ambient,
        ambient_level: 0,
        ..Default::default()
    };
    assert!(client.set_noise_control(invalid).is_err());

    // 4. 10-Band EQ (XM6 specific, no Clear Bass)
    let cap = client.get_eq_capability().unwrap();
    assert_eq!(cap.band_count, 10);
    assert_eq!(cap.step_count, 13);

    let preset_state = client.set_eq_preset(EqPreset::Vocal).unwrap();
    assert_eq!(preset_state.preset, EqPreset::Vocal);

    let custom_bands = [2, 1, 0, -1, 0, 1, 2, 3, 2, 1];
    let updated_eq = client.set_eq_bands(EqPreset::Custom1, &custom_bands).unwrap();
    assert_eq!(updated_eq.preset, EqPreset::Custom1);
    assert_eq!(updated_eq.bands_db, custom_bands.to_vec());

    assert!(client.set_eq_bands(EqPreset::Vocal, &custom_bands).is_err());

    // 5. DSEE Extreme
    assert_eq!(client.set_dsee(DseeMode::Off).unwrap(), DseeMode::Off);
    assert_eq!(client.set_dsee(DseeMode::Auto).unwrap(), DseeMode::Auto);

    // 6. Phase 2: Speak-to-Chat
    let stc = SpeakToChatState {
        enabled: true,
        sensitivity: SpeakToChatSensitivity::Low,
        timeout: SpeakToChatTimeout::Long,
    };
    assert_eq!(client.set_speak_to_chat(stc).unwrap(), stc);

    // 7. Phase 2: System Settings (Wear detection, Auto Power-Off, Touch panel, Sidetone)
    assert!(!client.set_pause_when_taken_off(false).unwrap());
    assert_eq!(
        client
            .set_auto_power_off(AutoPowerOffTimeout::After1Hour)
            .unwrap(),
        AutoPowerOffTimeout::After1Hour
    );
    assert!(!client.set_touch_panel(false).unwrap());
    assert!(client.set_sidetone(true).unwrap());

    // 8. Phase 2: Multipoint (Table 1 toggle + Table 2 0x0E device switching/disconnect)
    assert!(client.get_multipoint_enabled().unwrap());
    let devices = client.get_multipoint_devices().unwrap();
    assert_eq!(devices.len(), 3);
    let switched = client
        .switch_multipoint_device("AA:BB:CC:DD:EE:FF")
        .unwrap();
    assert!(switched
        .iter()
        .any(|d| d.address == "AA:BB:CC:DD:EE:FF" && d.active_playback));
    let after_disc = client
        .disconnect_multipoint_device("AA:BB:CC:DD:EE:FF")
        .unwrap();
    assert!(after_disc
        .iter()
        .any(|d| d.address == "AA:BB:CC:DD:EE:FF" && !d.connected));

    // 9. Phase 2: Apply full JSON Profile
    let mut profile = Profile::new("travel");
    profile.noise_control = Some(NoiseControlState {
        mode: NoiseControlMode::NoiseCancelling,
        ambient_level: 0,
        focus_on_voice: false,
        auto_ambient: false,
        adaptive_sensitivity: AdaptiveSensitivity::Standard,
    });
    profile.eq = Some(EqState {
        preset: EqPreset::Custom,
        bands_db: vec![3, 2, 1, 0, 0, 0, 1, 1, 2, 2],
    });
    profile.system = Some(SystemSettings {
        pause_when_taken_off: Some(true),
        auto_power_off: Some(AutoPowerOffTimeout::WhenTakenOff),
        touch_panel_enabled: Some(true),
        sidetone_enabled: Some(false),
    });
    let final_state = client.apply_profile(&profile, info).unwrap();
    assert_eq!(
        final_state.noise_control.unwrap().mode,
        NoiseControlMode::NoiseCancelling
    );
    assert_eq!(
        final_state.eq.unwrap().bands_db,
        vec![3, 2, 1, 0, 0, 0, 1, 1, 2, 2]
    );
    assert_eq!(final_state.system.unwrap().pause_when_taken_off, Some(true));

    // 10. Interleaved unsolicited notification from headset
    client
        .transport_mut()
        .push_notification(vec![opcode::BATTERY_NTFY_STATUS, 0x00, 80, 0x01]);
    let nc = client.get_noise_control().unwrap();
    assert_eq!(nc.mode, NoiseControlMode::NoiseCancelling);
    let queued = client.take_queued_events();
    assert_eq!(queued.len(), 1);
    assert!(matches!(
        queued[0],
        ProtocolEvent::Battery(b) if b.level == 80 && b.charging
    ));

    // 11. Direct poll_event
    client
        .transport_mut()
        .push_notification(vec![opcode::AUDIO_NTFY_PARAM, 0x01, 0x00]);
    let ev = client.poll_event(Duration::from_millis(50)).unwrap();
    assert_eq!(ev, Some(ProtocolEvent::Dsee(DseeMode::Off)));

    client.disconnect().unwrap();
}

/// Verifica que `send_and_expect_subtype` filtra por `(opcode, subtype)` y encola tramas
/// con el mismo opcode compartido (`0xF7`) pero subtipo distinto como eventos asíncronos.
#[test]
fn send_and_expect_subtype_disambiguates_shared_system_opcode() {
    let transport = MockTransport::default();
    let mut client = Xm6Client::new(transport);
    client.connect_and_init().unwrap();

    // Inyectar una respuesta/evento previo con opcode 0xF7 pero subtipo Speak-to-Chat (0x0C)
    // justo antes de consultar PauseWhenTakenOff (0xF7, subtipo 0x01).
    client.transport_mut().push_notification(vec![
        opcode::SYSTEM_RET_PARAM,
        subtype::SYSTEM_SPEAK_TO_CHAT,
        0x00,
        0x01,
    ]);

    let wear_pause = client.get_pause_when_taken_off().unwrap();
    assert!(wear_pause);

    // La trama de distinto subtipo no debe haberse perdido: debe quedar encolada como evento.
    let queued = client.take_queued_events();
    assert_eq!(queued, vec![ProtocolEvent::SpeakToChatEnabled(true)]);

    client.disconnect().unwrap();
}
