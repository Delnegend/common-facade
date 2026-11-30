use std::fmt;

use serde::Deserialize;
use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomBadge {
    #[serde(default)]
    pub label: String,
    pub image: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CiBadgeConfig {
    pub enabled: bool,
    pub workflow: String,
    pub branch: String,
}

impl Default for CiBadgeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            workflow: "ci.yml".to_string(),
            branch: "main".to_string(),
        }
    }
}

impl<'de> Deserialize<'de> for CiBadgeConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct CiVisitor;

        impl<'de> Visitor<'de> for CiVisitor {
            type Value = CiBadgeConfig;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a boolean or a map with optional 'workflow' and 'branch'")
            }

            fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
                Ok(CiBadgeConfig {
                    enabled: v,
                    workflow: "ci.yml".to_string(),
                    branch: "main".to_string(),
                })
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut workflow = String::new();
                let mut branch = String::new();
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "workflow" => {
                            workflow = map.next_value()?;
                        }
                        "branch" => {
                            branch = map.next_value()?;
                        }
                        other => {
                            return Err(de::Error::unknown_field(other, &["workflow", "branch"]));
                        }
                    }
                }
                if workflow.is_empty() {
                    workflow = "ci.yml".to_string();
                }
                if branch.is_empty() {
                    branch = "main".to_string();
                }
                Ok(CiBadgeConfig {
                    enabled: true,
                    workflow,
                    branch,
                })
            }
        }

        deserializer.deserialize_any(CiVisitor)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BadgesConfig {
    #[serde(default)]
    pub ci: CiBadgeConfig,
    #[serde(default)]
    pub release: bool,
    #[serde(default)]
    pub license: bool,
    #[serde(default)]
    pub custom: Vec<CustomBadge>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocEntry {
    pub title: String,
    pub path: String,
    pub description: String,
}

impl<'de> Deserialize<'de> for DocEntry {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct DocEntryVisitor;

        impl<'de> Visitor<'de> for DocEntryVisitor {
            type Value = DocEntry;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a string description or a map with title/path/description")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(DocEntry {
                    title: String::new(),
                    path: String::new(),
                    description: v.trim().to_string(),
                })
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut entry = DocEntry::default();
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "title" => entry.title = map.next_value()?,
                        "path" => entry.path = map.next_value()?,
                        "description" => entry.description = map.next_value()?,
                        other => {
                            return Err(de::Error::unknown_field(
                                other,
                                &["title", "path", "description"],
                            ));
                        }
                    }
                }
                Ok(entry)
            }
        }

        deserializer.deserialize_any(DocEntryVisitor)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentationConfig {
    pub architecture: DocEntry,
    pub development: DocEntry,
    pub deployment: DocEntry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LicenseHolder {
    Single(String),
    Multiple(Vec<String>),
}

impl<'de> Deserialize<'de> for LicenseHolder {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct HolderVisitor;

        impl<'de> Visitor<'de> for HolderVisitor {
            type Value = LicenseHolder;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a copyright holder string or list of strings")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(LicenseHolder::Single(v.to_string()))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element::<String>()? {
                    items.push(item);
                }
                Ok(LicenseHolder::Multiple(items))
            }
        }

        deserializer.deserialize_any(HolderVisitor)
    }
}

enum RawLicenseType {
    Unlicensed,
    List(Vec<String>),
}

impl<'de> Deserialize<'de> for RawLicenseType {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct TypeVisitor;

        impl<'de> Visitor<'de> for TypeVisitor {
            type Value = RawLicenseType;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("false or a list containing 'MIT' and/or 'APACHE-2.0'")
            }

            fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if v {
                    Err(de::Error::custom(
                        "field 'license.type' must be false or a list containing 'MIT' and/or 'APACHE-2.0'",
                    ))
                } else {
                    Ok(RawLicenseType::Unlicensed)
                }
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut types = Vec::new();
                while let Some(raw) = seq.next_element::<String>()? {
                    let norm = raw.trim().to_uppercase();
                    if norm != "MIT" && norm != "APACHE-2.0" {
                        return Err(de::Error::custom(format!(
                            "unsupported license '{raw}'; currently only 'MIT' and 'APACHE-2.0' are supported"
                        )));
                    }
                    types.push(norm);
                }
                if types.is_empty() {
                    return Err(de::Error::custom(
                        "field 'license.type' list cannot be empty",
                    ));
                }
                Ok(RawLicenseType::List(types))
            }
        }

        deserializer.deserialize_any(TypeVisitor)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LicenseConfig {
    pub unlicensed: bool,
    pub types: Vec<String>,
    pub holder: Option<LicenseHolder>,
    pub text: String,
    pub note: String,
    pub filename: String,
}

impl<'de> Deserialize<'de> for LicenseConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct LicenseVisitor;

        impl<'de> Visitor<'de> for LicenseVisitor {
            type Value = LicenseConfig;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a license configuration map")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut raw_type: Option<RawLicenseType> = None;
                let mut holder: Option<LicenseHolder> = None;
                let mut text = String::new();
                let mut note = String::new();
                let mut filename = String::new();

                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "year" => {
                            return Err(de::Error::custom(
                                "field 'license.year' is removed; current year is always used automatically",
                            ));
                        }
                        "type" => raw_type = Some(map.next_value()?),
                        "holder" => holder = Some(map.next_value()?),
                        "text" => text = map.next_value()?,
                        "note" => note = map.next_value()?,
                        "filename" => filename = map.next_value()?,
                        other => {
                            return Err(de::Error::custom(format!(
                                "unknown field in license: '{other}'"
                            )));
                        }
                    }
                }

                let Some(parsed_type) = raw_type else {
                    return Err(de::Error::custom("missing required field 'license.type'"));
                };

                let (unlicensed, types) = match parsed_type {
                    RawLicenseType::Unlicensed => (true, Vec::new()),
                    RawLicenseType::List(list) => (false, list),
                };

                Ok(LicenseConfig {
                    unlicensed,
                    types,
                    holder,
                    text,
                    note,
                    filename,
                })
            }
        }

        deserializer.deserialize_map(LicenseVisitor)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(rename = "$schema", default)]
    pub schema: String,
    pub name: String,
    pub repo: String,
    pub tagline: String,
    pub badges: BadgesConfig,
    pub quick_start: String,
    pub highlights: Vec<String>,
    pub documentation: DocumentationConfig,
    pub license: LicenseConfig,
}

impl Config {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("missing required field: 'name'".to_string());
        }
        if self.repo.trim().is_empty() {
            return Err("missing required field: 'repo'".to_string());
        }
        if self.tagline.trim().is_empty() {
            return Err("missing required field: 'tagline'".to_string());
        }
        if self.quick_start.trim().is_empty() {
            return Err("missing required field: 'quick_start'".to_string());
        }
        if self.highlights.is_empty() {
            return Err("field 'highlights' must be a non-empty list of strings".to_string());
        }
        let filename = &self.license.filename;
        if !filename.is_empty()
            && (filename == "."
                || filename == ".."
                || filename.contains(['/', '\\', ':'])
                || ["README.md", "README.yml", "README.yaml"]
                    .iter()
                    .any(|reserved| filename.eq_ignore_ascii_case(reserved)))
        {
            return Err("field 'license.filename' must be a plain filename that does not collide with a README file".to_string());
        }
        Ok(())
    }

    pub fn parse(data: &str) -> Result<Self, String> {
        let cfg: Self =
            serde_saphyr::from_str(data).map_err(|err| format!("YAML validation error: {err}"))?;
        cfg.validate()?;
        Ok(cfg)
    }
}
