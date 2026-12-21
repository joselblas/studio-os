//! AI Core OS — Settings Platform (Rust implementation)
//!
//! Reusable settings infrastructure. Single implementation in Rust.
//! TypeScript and Python bindings call into this crate.

use ai_core_contracts::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use thiserror::Error;

pub const SETTINGS_CONTRACT_VERSION: &str = "1.0.0";
pub const SETTINGS_SDK_VERSION: &str = "0.1.0";

// ─── Settings-Specific Types ───────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingsValueType {
    String,
    Number,
    Boolean,
    Enum,
    StringArray,
    SecretReference,
    Json,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsValidation {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enum_values: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_items: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_items: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsDefinition {
    pub id: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(rename = "type")]
    pub value_type: SettingsValueType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_value: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validation: Option<SettingsValidation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sensitive: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_required: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsSection {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub order: i32,
    pub definitions: Vec<SettingsDefinition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_required: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsValue {
    pub id: String,
    pub value: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validated: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsSnapshot {
    pub section_id: String,
    pub values: HashMap<String, SettingsValue>,
    pub captured_at: String,
    pub version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsEventType {
    SectionLoaded,
    ValueChanged,
    ValueSaved,
    ValidationFailed,
    PermissionDenied,
    MigrationApplied,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsEvent {
    #[serde(rename = "type")]
    pub event_type: SettingsEventType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_id: Option<String>,
    pub timestamp: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<HashMap<String, serde_json::Value>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingsPermission {
    Read,
    Write,
    Delete,
    Export,
    Reset,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsPermissionResult {
    pub allowed: bool,
    pub permission: SettingsPermission,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingsDiagnosticLevel {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsDiagnostic {
    pub level: SettingsDiagnosticLevel,
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_id: Option<String>,
    pub timestamp: String,
}

// ─── Errors ────────────────────────────────────────────────────────────────

#[derive(Error, Debug)]
pub enum SettingsError {
    #[error("Section already registered: {0}")]
    SectionAlreadyExists(String),
    #[error("Section not found: {0}")]
    SectionNotFound(String),
    #[error("Value not found: {0}")]
    ValueNotFound(String),
    #[error("Validation failed: {0}")]
    ValidationFailed(String),
    #[error("Persistence error: {0}")]
    PersistenceError(String),
}

// ─── Persistence Trait ─────────────────────────────────────────────────────

#[async_trait::async_trait]
pub trait SettingsPersistence: Send + Sync {
    async fn load_section(
        &self,
        section_id: &str,
    ) -> Result<HashMap<String, serde_json::Value>, SettingsError>;
    async fn save_value(
        &self,
        section_id: &str,
        value_id: &str,
        value: serde_json::Value,
    ) -> Result<(), SettingsError>;
    async fn save_values(
        &self,
        section_id: &str,
        values: HashMap<String, serde_json::Value>,
    ) -> Result<(), SettingsError>;
    async fn delete_value(&self, section_id: &str, value_id: &str) -> Result<(), SettingsError>;
    async fn export_all(&self) -> Result<HashMap<String, serde_json::Value>, SettingsError>;
    async fn import_all(&self, data: HashMap<String, serde_json::Value>)
        -> Result<(), SettingsError>;
}

// ─── Validation ────────────────────────────────────────────────────────────

pub fn validate_value(
    definition: &SettingsDefinition,
    value: &serde_json::Value,
) -> Vec<String> {
    let mut errors = Vec::new();
    let Some(v) = &definition.validation else {
        return errors;
    };

    // Required check
    if v.required.unwrap_or(false)
        && (value.is_null() || value.as_str() == Some(""))
    {
        errors.push(format!("{} is required", definition.label));
        return errors;
    }

    // Skip if empty and not required
    if value.is_null() || value.as_str() == Some("") {
        return errors;
    }

    match definition.value_type {
        SettingsValueType::String => {
            if let Some(s) = value.as_str() {
                if let Some(pattern) = &v.pattern {
                    if let Ok(re) = regex::Regex::new(pattern) {
                        if !re.is_match(s) {
                            errors.push(format!(
                                "{} does not match the required pattern",
                                definition.label
                            ));
                        }
                    }
                }
            } else {
                errors.push(format!("{} must be a string", definition.label));
            }
        }
        SettingsValueType::Number => {
            if let Some(n) = value.as_f64() {
                if let Some(min) = v.min {
                    if n < min {
                        errors.push(format!("{} must be >= {}", definition.label, min));
                    }
                }
                if let Some(max) = v.max {
                    if n > max {
                        errors.push(format!("{} must be <= {}", definition.label, max));
                    }
                }
            } else {
                errors.push(format!("{} must be a number", definition.label));
            }
        }
        SettingsValueType::Boolean => {
            if !value.is_boolean() {
                errors.push(format!("{} must be a boolean", definition.label));
            }
        }
        SettingsValueType::Enum => {
            if let Some(s) = value.as_str() {
                if let Some(enum_values) = &v.enum_values {
                    if !enum_values.contains(&s.to_string()) {
                        errors.push(format!(
                            "{} must be one of: {}",
                            definition.label,
                            enum_values.join(", ")
                        ));
                    }
                }
            } else {
                errors.push(format!("{} must be a string", definition.label));
            }
        }
        SettingsValueType::StringArray => {
            if let Some(arr) = value.as_array() {
                if let Some(min_items) = v.min_items {
                    if arr.len() < min_items {
                        errors.push(format!(
                            "{} must have at least {} items",
                            definition.label, min_items
                        ));
                    }
                }
                if let Some(max_items) = v.max_items {
                    if arr.len() > max_items {
                        errors.push(format!(
                            "{} must have at most {} items",
                            definition.label, max_items
                        ));
                    }
                }
                if !arr.iter().all(|item| item.is_string()) {
                    errors.push(format!("{} must contain only strings", definition.label));
                }
            } else {
                errors.push(format!("{} must be an array", definition.label));
            }
        }
        SettingsValueType::SecretReference | SettingsValueType::Json => {
            // Host-specific validation
        }
    }

    errors
}

pub fn validate_section(
    section: &SettingsSection,
    values: &HashMap<String, serde_json::Value>,
) -> HashMap<String, Vec<String>> {
    let mut result = HashMap::new();
    for def in &section.definitions {
        let value = values.get(&def.id).unwrap_or(&serde_json::Value::Null);
        let errors = validate_value(def, value);
        if !errors.is_empty() {
            result.insert(def.id.clone(), errors);
        }
    }
    result
}

// ─── Settings Registry ─────────────────────────────────────────────────────

pub struct SettingsRegistry {
    sections: RwLock<HashMap<String, SettingsSection>>,
}

impl SettingsRegistry {
    pub fn new() -> Self {
        Self {
            sections: RwLock::new(HashMap::new()),
        }
    }

    pub fn register_section(&self, section: SettingsSection) -> Result<(), SettingsError> {
        let mut sections = self.sections.write().unwrap();
        if sections.contains_key(&section.id) {
            return Err(SettingsError::SectionAlreadyExists(section.id));
        }
        sections.insert(section.id.clone(), section);
        Ok(())
    }

    pub fn unregister_section(&self, section_id: &str) {
        self.sections.write().unwrap().remove(section_id);
    }

    pub fn get_section(&self, section_id: &str) -> Option<SettingsSection> {
        self.sections.read().unwrap().get(section_id).cloned()
    }

    pub fn list_sections(&self) -> Vec<SettingsSection> {
        let mut sections: Vec<_> = self.sections.read().unwrap().values().cloned().collect();
        sections.sort_by_key(|s| s.order);
        sections
    }

    pub fn get_definition(
        &self,
        section_id: &str,
        value_id: &str,
    ) -> Option<SettingsDefinition> {
        self.get_section(section_id)?
            .definitions
            .into_iter()
            .find(|d| d.id == value_id)
    }
}

impl Default for SettingsRegistry {
    fn default() -> Self {
        Self::new()
    }
}

// ─── Settings Manager ──────────────────────────────────────────────────────

pub struct SettingsManager {
    registry: Arc<SettingsRegistry>,
    persistence: RwLock<Option<Arc<dyn SettingsPersistence>>>,
    cache: RwLock<HashMap<String, HashMap<String, serde_json::Value>>>,
}

impl SettingsManager {
    pub fn new(persistence: Option<Arc<dyn SettingsPersistence>>) -> Self {
        Self {
            registry: Arc::new(SettingsRegistry::new()),
            persistence: RwLock::new(persistence),
            cache: RwLock::new(HashMap::new()),
        }
    }

    pub fn set_persistence(&self, persistence: Arc<dyn SettingsPersistence>) {
        *self.persistence.write().unwrap() = Some(persistence);
    }

    pub fn registry(&self) -> Arc<SettingsRegistry> {
        Arc::clone(&self.registry)
    }

    pub async fn register_section(&self, section: SettingsSection) -> Result<(), SettingsError> {
        self.registry.register_section(section.clone())?;
        if let Some(persistence) = self.persistence.read().unwrap().as_ref() {
            let values = persistence.load_section(&section.id).await?;
            self.cache
                .write()
                .unwrap()
                .insert(section.id.clone(), values);
        }
        Ok(())
    }

    pub async fn get_values(
        &self,
        section_id: &str,
    ) -> Result<HashMap<String, serde_json::Value>, SettingsError> {
        if let Some(cached) = self.cache.read().unwrap().get(section_id) {
            return Ok(cached.clone());
        }
        if let Some(persistence) = self.persistence.read().unwrap().as_ref() {
            let values = persistence.load_section(section_id).await?;
            self.cache
                .write()
                .unwrap()
                .insert(section_id.to_string(), values.clone());
            return Ok(values);
        }
        Ok(HashMap::new())
    }

    pub async fn get_value(
        &self,
        section_id: &str,
        value_id: &str,
    ) -> Result<Option<(SettingsDefinition, serde_json::Value, Vec<String>)>, SettingsError> {
        let section = self
            .registry
            .get_section(section_id)
            .ok_or_else(|| SettingsError::SectionNotFound(section_id.to_string()))?;
        let definition = section
            .definitions
            .iter()
            .find(|d| d.id == value_id)
            .cloned()
            .ok_or_else(|| SettingsError::ValueNotFound(value_id.to_string()))?;
        let values = self.get_values(section_id).await?;
        let value = values
            .get(value_id)
            .cloned()
            .or(definition.default_value.clone())
            .unwrap_or(serde_json::Value::Null);
        let errors = validate_value(&definition, &value);
        Ok(Some((definition, value, errors)))
    }

    pub async fn set_value(
        &self,
        section_id: &str,
        value_id: &str,
        value: serde_json::Value,
    ) -> Result<Vec<String>, SettingsError> {
        let section = self
            .registry
            .get_section(section_id)
            .ok_or_else(|| SettingsError::SectionNotFound(section_id.to_string()))?;
        let definition = section
            .definitions
            .iter()
            .find(|d| d.id == value_id)
            .ok_or_else(|| SettingsError::ValueNotFound(value_id.to_string()))?;

        let errors = validate_value(definition, &value);
        if !errors.is_empty() {
            return Ok(errors);
        }

        let mut values = self.get_values(section_id).await?;
        values.insert(value_id.to_string(), value.clone());
        self.cache
            .write()
            .unwrap()
            .insert(section_id.to_string(), values);

        if let Some(persistence) = self.persistence.read().unwrap().as_ref() {
            persistence
                .save_value(section_id, value_id, value)
                .await?;
        }

        Ok(vec![])
    }

    pub async fn set_values(
        &self,
        section_id: &str,
        updates: HashMap<String, serde_json::Value>,
    ) -> Result<HashMap<String, Vec<String>>, SettingsError> {
        let section = self
            .registry
            .get_section(section_id)
            .ok_or_else(|| SettingsError::SectionNotFound(section_id.to_string()))?;

        let mut all_errors = HashMap::new();
        for (value_id, value) in &updates {
            let Some(definition) = section.definitions.iter().find(|d| &d.id == value_id) else {
                all_errors.insert(value_id.clone(), vec![format!("Value not found: {}", value_id)]);
                continue;
            };
            let errors = validate_value(definition, value);
            if !errors.is_empty() {
                all_errors.insert(value_id.clone(), errors);
            }
        }

        if !all_errors.is_empty() {
            return Ok(all_errors);
        }

        let mut values = self.get_values(section_id).await?;
        values.extend(updates.clone());
        self.cache
            .write()
            .unwrap()
            .insert(section_id.to_string(), values);

        if let Some(persistence) = self.persistence.read().unwrap().as_ref() {
            persistence.save_values(section_id, updates).await?;
        }

        Ok(HashMap::new())
    }

    pub async fn reset_value(&self, section_id: &str, value_id: &str) -> Result<(), SettingsError> {
        let section = self
            .registry
            .get_section(section_id)
            .ok_or_else(|| SettingsError::SectionNotFound(section_id.to_string()))?;
        let definition = section
            .definitions
            .iter()
            .find(|d| d.id == value_id)
            .ok_or_else(|| SettingsError::ValueNotFound(value_id.to_string()))?;

        let mut values = self.get_values(section_id).await?;
        if let Some(default) = &definition.default_value {
            values.insert(value_id.to_string(), default.clone());
        } else {
            values.remove(value_id);
        }
        self.cache
            .write()
            .unwrap()
            .insert(section_id.to_string(), values);

        if let Some(persistence) = self.persistence.read().unwrap().as_ref() {
            persistence.delete_value(section_id, value_id).await?;
        }

        Ok(())
    }

    pub async fn validate_section(
        &self,
        section_id: &str,
    ) -> Result<HashMap<String, Vec<String>>, SettingsError> {
        let section = self
            .registry
            .get_section(section_id)
            .ok_or_else(|| SettingsError::SectionNotFound(section_id.to_string()))?;
        let values = self.get_values(section_id).await?;
        Ok(validate_section(&section, &values))
    }

    pub async fn get_diagnostics(
        &self,
        section_id: &str,
    ) -> Result<Vec<SettingsDiagnostic>, SettingsError> {
        let mut diagnostics = Vec::new();
        let errors = self.validate_section(section_id).await?;
        let section = self.registry.get_section(section_id);
        let now = chrono::Utc::now().to_rfc3339();

        for (value_id, msgs) in errors {
            for message in msgs {
                diagnostics.push(SettingsDiagnostic {
                    level: SettingsDiagnosticLevel::Error,
                    code: "VALIDATION_FAILED".to_string(),
                    message,
                    section_id: Some(section_id.to_string()),
                    value_id: Some(value_id.clone()),
                    timestamp: now.clone(),
                });
            }
        }

        if let Some(section) = section {
            let values = self.get_values(section_id).await?;
            for def in &section.definitions {
                if def.validation.as_ref().and_then(|v| v.required).unwrap_or(false)
                    && !values.contains_key(&def.id)
                {
                    diagnostics.push(SettingsDiagnostic {
                        level: SettingsDiagnosticLevel::Warning,
                        code: "REQUIRED_MISSING".to_string(),
                        message: format!("{} is required but not set", def.label),
                        section_id: Some(section_id.to_string()),
                        value_id: Some(def.id.clone()),
                        timestamp: now.clone(),
                    });
                }
            }
        }

        Ok(diagnostics)
    }

    pub async fn create_snapshot(&self) -> Result<Vec<SettingsSnapshot>, SettingsError> {
        let mut snapshots = Vec::new();
        let now = chrono::Utc::now().to_rfc3339();

        for section in self.registry.list_sections() {
            let values = self.get_values(&section.id).await?;
            let mut snapshot_values = HashMap::new();
            for (id, value) in values {
                snapshot_values.insert(
                    id.clone(),
                    SettingsValue {
                        id,
                        value,
                        updated_at: Some(now.clone()),
                        validated: Some(true),
                        errors: None,
                    },
                );
            }
            snapshots.push(SettingsSnapshot {
                section_id: section.id.clone(),
                values: snapshot_values,
                captured_at: now.clone(),
                version: SETTINGS_CONTRACT_VERSION.to_string(),
            });
        }

        Ok(snapshots)
    }
}

// ─── Factory ───────────────────────────────────────────────────────────────

pub fn create_settings_manager(
    persistence: Option<Arc<dyn SettingsPersistence>>,
) -> SettingsManager {
    SettingsManager::new(persistence)
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn general_section() -> SettingsSection {
        SettingsSection {
            id: "general".to_string(),
            title: "General".to_string(),
            description: Some("General preferences".to_string()),
            order: 1,
            definitions: vec![
                SettingsDefinition {
                    id: "language".to_string(),
                    label: "Language".to_string(),
                    description: None,
                    value_type: SettingsValueType::Enum,
                    default_value: Some(serde_json::json!("en")),
                    validation: Some(SettingsValidation {
                        required: Some(true),
                        min: None,
                        max: None,
                        pattern: None,
                        enum_values: Some(vec!["en".to_string(), "es".to_string()]),
                        min_items: None,
                        max_items: None,
                    }),
                    sensitive: None,
                    permission_required: None,
                },
                SettingsDefinition {
                    id: "topN".to_string(),
                    label: "Top shortlist size".to_string(),
                    description: None,
                    value_type: SettingsValueType::Number,
                    default_value: Some(serde_json::json!(5)),
                    validation: Some(SettingsValidation {
                        required: None,
                        min: Some(1.0),
                        max: Some(20.0),
                        pattern: None,
                        enum_values: None,
                        min_items: None,
                        max_items: None,
                    }),
                    sensitive: None,
                    permission_required: None,
                },
            ],
            permission_required: None,
        }
    }

    #[test]
    fn test_registry_register_and_list() {
        let registry = SettingsRegistry::new();
        registry.register_section(general_section()).unwrap();
        let sections = registry.list_sections();
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].id, "general");
    }

    #[test]
    fn test_registry_duplicate_throws() {
        let registry = SettingsRegistry::new();
        registry.register_section(general_section()).unwrap();
        assert!(registry.register_section(general_section()).is_err());
    }

    #[test]
    fn test_validate_enum() {
        let section = general_section();
        let def = &section.definitions[0];
        assert!(validate_value(def, &serde_json::json!("fr")).len() > 0);
        assert_eq!(validate_value(def, &serde_json::json!("en")).len(), 0);
    }

    #[test]
    fn test_validate_number_range() {
        let section = general_section();
        let def = &section.definitions[1];
        assert!(validate_value(def, &serde_json::json!(0)).len() > 0);
        assert!(validate_value(def, &serde_json::json!(25)).len() > 0);
        assert_eq!(validate_value(def, &serde_json::json!(5)).len(), 0);
    }

    #[tokio::test]
    async fn test_manager_set_and_get_value() {
        let manager = SettingsManager::new(None);
        manager.register_section(general_section()).await.unwrap();

        let result = manager
            .set_value("general", "language", serde_json::json!("es"))
            .await
            .unwrap();
        assert_eq!(result.len(), 0);

        let value = manager.get_value("general", "language").await.unwrap();
        assert!(value.is_some());
        let (_, val, errors) = value.unwrap();
        assert_eq!(val, serde_json::json!("es"));
        assert_eq!(errors.len(), 0);
    }

    #[tokio::test]
    async fn test_manager_rejects_invalid_value() {
        let manager = SettingsManager::new(None);
        manager.register_section(general_section()).await.unwrap();

        let result = manager
            .set_value("general", "language", serde_json::json!("fr"))
            .await
            .unwrap();
        assert!(!result.is_empty());
    }
}
