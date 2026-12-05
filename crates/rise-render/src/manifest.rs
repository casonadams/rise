use std::collections::BTreeMap;

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct AssetSource {
    pub id: String,
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AssetManifest {
    pub license: String,
    pub sources: Vec<AssetSource>,
    pub buildings: BTreeMap<String, BTreeMap<String, String>>,
    pub units: BTreeMap<String, BTreeMap<String, String>>,
}

impl AssetManifest {
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    pub fn building_model(&self, age: &str, kind: &str) -> Option<&str> {
        self.buildings
            .get(age)
            .and_then(|m| m.get(kind))
            .map(String::as_str)
    }

    pub fn unit_model(&self, age: &str, kind: &str) -> Option<&str> {
        self.units
            .get(age)
            .and_then(|m| m.get(kind))
            .map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_manifest_parses_ancient_entries() {
        let raw = include_str!("../../../assets/manifest.json");
        let manifest = AssetManifest::from_json(raw).expect("manifest.json must be valid");
        assert_eq!(manifest.license, "CC0-1.0");
        assert!(manifest.building_model("Ancient", "City").is_some());
        assert!(manifest.unit_model("Ancient", "Hoplite").is_some());
    }
}
