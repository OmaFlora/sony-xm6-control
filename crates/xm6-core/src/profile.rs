//! Esquema JSON versionado y almacén local en disco para perfiles de Sony WH-1000XM6.
//!
//! Un [`Profile`] agrupa de forma declarativa y opcional control de ruido, EQ de 10 bandas,
//! DSEE Extreme, Speak-to-Chat, ajustes del sistema y estado de Multipoint. Antes de guardar,
//! importar o aplicar un perfil se ejecuta [`Profile::validate`] para prevenir nombres con
//! *path traversal*, versiones desconocidas o valores fuera de rango.

use crate::error::{Result, Xm6Error};
use crate::types::{
    DseeMode, EqState, NoiseControlMode, NoiseControlState, SpeakToChatState, SystemSettings,
    XM6_EQ_MAX_DB, XM6_EQ_MIN_DB,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Versión actual del esquema JSON para perfiles almacenados o exportados.
pub const PROFILE_SCHEMA_VERSION: u32 = 1;

/// Perfil JSON reutilizable y exportable que combina ajustes de audio y sistema del WH-1000XM6.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// Versión de esquema (debe coincidir con [`PROFILE_SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// Nombre identificador único (`1..=64` caracteres ASCII alfanuméricos, `-` o `_`).
    pub name: String,
    /// Descripción opcional legible para el usuario.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Ajuste opcional de control de ruido (ANC / Ambiente / Off).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise_control: Option<NoiseControlState>,
    /// Ajuste opcional del ecualizador (preset y opcionalmente 10 bandas en dB).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eq: Option<EqState>,
    /// Ajuste opcional de DSEE Extreme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dsee: Option<DseeMode>,
    /// Ajuste opcional de Speak-to-Chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speak_to_chat: Option<SpeakToChatState>,
    /// Ajustes opcionales del sistema (detección de uso, auto-apagado, táctil, sidetone).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<SystemSettings>,
    /// Interruptor opcional de Multipoint (conexión simultánea a 2 hosts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multipoint_enabled: Option<bool>,
}

impl Profile {
    /// Crea un perfil vacío con el nombre indicado y la versión de esquema actual.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            schema_version: PROFILE_SCHEMA_VERSION,
            name: name.into(),
            description: None,
            noise_control: None,
            eq: None,
            dsee: None,
            speak_to_chat: None,
            system: None,
            multipoint_enabled: None,
        }
    }

    /// Ejecuta validación estricta de esquema, nombre y rangos antes de guardar, importar o aplicar.
    ///
    /// # Reglas comprobadas
    /// - `schema_version == PROFILE_SCHEMA_VERSION`.
    /// - `name` válido según [`validate_profile_name`] (sin espacios ni separadores de ruta).
    /// - Si `noise_control` está en modo `Ambient`, `ambient_level` debe estar en `1..=20`.
    /// - Si `eq` incluye bandas, deben ser exactamente 10 valores dentro de `-6..=+6` dB.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != PROFILE_SCHEMA_VERSION {
            return Err(Xm6Error::InvalidParameter(format!(
                "unsupported profile schema_version {} (expected {})",
                self.schema_version, PROFILE_SCHEMA_VERSION
            )));
        }

        validate_profile_name(&self.name)?;

        if let Some(nc) = self.noise_control {
            if nc.mode == NoiseControlMode::Ambient && !(1..=20).contains(&nc.ambient_level) {
                return Err(Xm6Error::InvalidParameter(format!(
                    "profile '{}' has invalid ambient_level {} (expected 1..=20)",
                    self.name, nc.ambient_level
                )));
            }
        }

        if let Some(ref eq) = self.eq {
            if !eq.bands_db.is_empty() {
                if eq.bands_db.len() != 10 {
                    return Err(Xm6Error::InvalidParameter(format!(
                        "profile '{}' must specify 0 or 10 EQ bands for WH-1000XM6, got {}",
                        self.name,
                        eq.bands_db.len()
                    )));
                }
                for (idx, &db) in eq.bands_db.iter().enumerate() {
                    if !(XM6_EQ_MIN_DB..=XM6_EQ_MAX_DB).contains(&db) {
                        return Err(Xm6Error::InvalidParameter(format!(
                            "profile '{}' EQ band {} out of range ({}..={} dB): {}",
                            self.name,
                            idx + 1,
                            XM6_EQ_MIN_DB,
                            XM6_EQ_MAX_DB,
                            db
                        )));
                    }
                }
            }
        }

        Ok(())
    }

    /// Valida y serializa el perfil a JSON formateado con sangría legible.
    pub fn to_json_pretty(&self) -> Result<String> {
        self.validate()?;
        serde_json::to_string_pretty(self)
            .map_err(|e| Xm6Error::InvalidParameter(format!("failed to serialize profile: {e}")))
    }

    /// Deserializa un perfil desde JSON y lo valida con [`Profile::validate`].
    pub fn from_json_str(json: &str) -> Result<Self> {
        let profile: Self = serde_json::from_str(json)
            .map_err(|e| Xm6Error::InvalidParameter(format!("invalid profile JSON: {e}")))?;
        profile.validate()?;
        Ok(profile)
    }
}

/// Valida que un nombre de perfil sea seguro para usarse como nombre de archivo.
///
/// Exige entre 1 y 64 caracteres sin espacios iniciales ni finales, compuestos solo por
/// letras ASCII, dígitos, `'-'` o `'_'`. Evita *path traversal* (`../`, `/`, `\`).
pub fn validate_profile_name(name: &str) -> Result<()> {
    if name.is_empty() || name.len() > 64 {
        return Err(Xm6Error::InvalidParameter(
            "profile name must be 1..=64 characters".into(),
        ));
    }
    if name != name.trim() {
        return Err(Xm6Error::InvalidParameter(format!(
            "profile name '{name}' must not have leading or trailing whitespace"
        )));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return Err(Xm6Error::InvalidParameter(format!(
            "profile name '{name}' may only contain ASCII letters, digits, '-' and '_'"
        )));
    }
    Ok(())
}

/// Almacén local respaldado por un directorio donde cada perfil se guarda como `<name>.json`.
#[derive(Debug, Clone)]
pub struct ProfileStore {
    root: PathBuf,
}

impl ProfileStore {
    /// Crea un almacén apuntando al directorio `root` (se crea bajo demanda al guardar).
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Resuelve el directorio de perfiles por defecto según el sistema operativo.
    ///
    /// Orden de prioridad:
    /// 1. `$XDG_CONFIG_HOME/sony-xm6-control/profiles` (Linux / Unix)
    /// 2. `$HOME/.config/sony-xm6-control/profiles` (Linux / macOS)
    /// 3. `%APPDATA%/sony-xm6-control/profiles` (Windows)
    /// 4. `./.xm6-profiles` como último recurso.
    pub fn default_dir() -> PathBuf {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join("sony-xm6-control").join("profiles");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home)
                    .join(".config")
                    .join("sony-xm6-control")
                    .join("profiles");
            }
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata)
                    .join("sony-xm6-control")
                    .join("profiles");
            }
        }
        PathBuf::from(".xm6-profiles")
    }

    /// Devuelve la ruta raíz configurada para este almacén.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Resuelve y valida la ruta `<root>/<name>.json` para el perfil solicitado.
    fn path_for(&self, name: &str) -> Result<PathBuf> {
        validate_profile_name(name)?;
        Ok(self.root.join(format!("{name}.json")))
    }

    /// Lista todos los perfiles `.json` válidos dentro del directorio, ordenados alfabéticamente.
    ///
    /// Si el directorio aún no existe devuelve una lista vacía. Archivos corruptos o no válidos
    /// se omiten para no bloquear el listado del resto.
    pub fn list(&self) -> Result<Vec<Profile>> {
        if !self.root.exists() {
            return Ok(Vec::new());
        }
        let entries = fs::read_dir(&self.root)
            .map_err(|e| Xm6Error::InvalidParameter(format!("failed to read profiles dir: {e}")))?;

        let mut profiles = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                if let Ok(content) = fs::read_to_string(&path) {
                    if let Ok(profile) = Profile::from_json_str(&content) {
                        profiles.push(profile);
                    }
                }
            }
        }
        profiles.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(profiles)
    }

    /// Carga y valida el perfil `<name>.json` desde el almacén local.
    pub fn load(&self, name: &str) -> Result<Profile> {
        let path = self.path_for(name)?;
        let content = fs::read_to_string(&path).map_err(|e| {
            Xm6Error::InvalidParameter(format!(
                "profile '{name}' not found ({}): {e}",
                path.display()
            ))
        })?;
        Profile::from_json_str(&content)
    }

    /// Valida y persiste un perfil en `<root>/<name>.json`, creando el directorio si no existe.
    pub fn save(&self, profile: &Profile) -> Result<PathBuf> {
        profile.validate()?;
        fs::create_dir_all(&self.root)
            .map_err(|e| Xm6Error::InvalidParameter(format!("failed to create profiles dir: {e}")))?;
        let path = self.path_for(&profile.name)?;
        let json = profile.to_json_pretty()?;
        fs::write(&path, json)
            .map_err(|e| Xm6Error::InvalidParameter(format!("failed to write profile: {e}")))?;
        Ok(path)
    }

    /// Elimina del almacén el archivo `<name>.json`.
    pub fn delete(&self, name: &str) -> Result<()> {
        let path = self.path_for(name)?;
        fs::remove_file(&path).map_err(|e| {
            Xm6Error::InvalidParameter(format!("failed to delete profile '{name}': {e}"))
        })
    }

    /// Exporta un perfil almacenado a una ruta externa `dest` en JSON formateado.
    pub fn export_to(&self, name: &str, dest: &Path) -> Result<()> {
        let profile = self.load(name)?;
        let json = profile.to_json_pretty()?;
        fs::write(dest, json)
            .map_err(|e| Xm6Error::InvalidParameter(format!("failed to export profile: {e}")))
    }

    /// Lee, valida e importa un archivo JSON externo dentro del almacén local.
    pub fn import_from(&self, src: &Path) -> Result<Profile> {
        let content = fs::read_to_string(src).map_err(|e| {
            Xm6Error::InvalidParameter(format!("failed to read {}: {e}", src.display()))
        })?;
        let profile = Profile::from_json_str(&content)?;
        self.save(&profile)?;
        Ok(profile)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::EqPreset;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Genera una ruta temporal única para aislar pruebas en disco.
    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("xm6-profile-test-{label}-{nanos}"))
    }

    /// Verifica guardado, carga, exportación, borrado, importación y listado de un perfil completo.
    #[test]
    fn validates_and_roundtrips_json_profile() {
        let dir = unique_temp_dir("roundtrip");
        let store = ProfileStore::new(&dir);

        let mut profile = Profile::new("studio_focus");
        profile.description = Some("ANC + flat custom EQ".into());
        profile.noise_control = Some(NoiseControlState {
            mode: NoiseControlMode::NoiseCancelling,
            ambient_level: 0,
            focus_on_voice: false,
            auto_ambient: false,
            adaptive_sensitivity: crate::types::AdaptiveSensitivity::Standard,
        });
        profile.eq = Some(EqState {
            preset: EqPreset::Custom,
            bands_db: vec![1, 1, 0, 0, 0, 1, 1, 0, 1, 2],
        });
        profile.dsee = Some(DseeMode::Auto);

        store.save(&profile).unwrap();
        let loaded = store.load("studio_focus").unwrap();
        assert_eq!(loaded, profile);

        let export_path = std::env::temp_dir().join(format!(
            "xm6-profile-export-{}.json",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        store.export_to("studio_focus", &export_path).unwrap();
        store.delete("studio_focus").unwrap();
        assert!(store.load("studio_focus").is_err());

        let imported = store.import_from(&export_path).unwrap();
        assert_eq!(imported, profile);
        assert_eq!(store.list().unwrap().len(), 1);

        let _ = fs::remove_file(&export_path);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Verifica el rechazo de versiones inválidas, path traversal, espacios y bandas fuera de rango.
    #[test]
    fn rejects_invalid_schema_and_unsafe_names() {
        let bad_schema = r#"{"schema_version":99,"name":"test"}"#;
        assert!(Profile::from_json_str(bad_schema).is_err());

        let traversal = r#"{"schema_version":1,"name":"../escape"}"#;
        assert!(Profile::from_json_str(traversal).is_err());

        let spaced_name = r#"{"schema_version":1,"name":" studio "}"#;
        assert!(Profile::from_json_str(spaced_name).is_err());

        let bad_bands =
            r#"{"schema_version":1,"name":"bad_eq","eq":{"preset":"custom","bands_db":[1,2,3]}}"#;
        assert!(Profile::from_json_str(bad_bands).is_err());

        let out_of_range = r#"{"schema_version":1,"name":"bad_range","eq":{"preset":"off","bands_db":[0,0,0,0,0,0,0,0,0,9]}}"#;
        assert!(Profile::from_json_str(out_of_range).is_err());
    }
}
