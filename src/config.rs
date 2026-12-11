use std::collections::HashMap;

use serde::Deserialize;

use crate::project::ProjectConfig;

/// Raw config file model parsed from config.toml.
#[derive(Debug, Deserialize)]
pub struct ConfigFile {
    /// Global app configuration.
    app: AppConfig,
    /// Project definitions loaded from config.toml.
    projects: Vec<ProjectConfig>,
}

/// Application-level settings loaded from config.toml.
#[derive(Debug, Deserialize)]
pub struct AppConfig {
    /// Base image registry hostname used to tag images.
    /// Can be any valid container registry (e.g., Docker Hub, ECR, GCR).
    /// Examples: "ghcr.io/my-org", "123456789012.dkr.ecr.us-west-2.amazonaws.com/my-repo"
    pub registry: String,
}

/// Runtime configuration parsed from `config.toml`.
/// Used in shared application state.
#[derive(Debug)]
pub struct HookConfig {
    /// Application-wide configuration.
    pub app: AppConfig,
    /// Project configs keyed by slug for quick lookup.
    pub projects: HashMap<String, ProjectConfig>,
}

/// Load and validate configuration from `config.toml`.
///
/// Expects `config.toml` to be in the current working directory, which is `/app` when running
/// in containers or the project root when running locally.
pub fn load() -> Result<HookConfig, String> {
    // read projects config file
    let file_string = std::fs::read_to_string("config.toml")
        .map_err(|_| "Could not read config.toml file!".to_string())?;

    load_from_str(&file_string)
}

/// Parse and validate configuration from a TOML string.
///
/// Split out from `load` so configuration can be exercised in tests without
/// depending on the process working directory.
pub fn load_from_str(file_string: &str) -> Result<HookConfig, String> {
    let config_file: ConfigFile = toml::from_str(file_string)
        .map_err(|e| format!("Could not parse config.toml file: {}", e))?;

    validate(&config_file)?;

    let mut config: HashMap<String, ProjectConfig> = HashMap::new();

    config_file.projects.into_iter().for_each(|project| {
        config.insert(project.slug().to_owned(), project);
    });

    let config = HookConfig {
        app: config_file.app,
        projects: config,
    };

    log(&config);

    Ok(config)
}

/// Fail-fast validation of the loaded configuration.
fn validate(config: &ConfigFile) -> Result<(), String> {
    // app.registry should not be empty
    if config.app.registry.trim().is_empty() {
        return Err("`app.registry` must not be empty!".to_string());
    }

    for project in &config.projects {
        project.validate()?;
    }

    Ok(())
}

/// Emit debug logs about loaded configuration.
fn log(config: &HookConfig) {
    tracing::info!("Configured image registry: {}", config.app.registry);
    tracing::info!("Loaded {} project(s):", config.projects.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_config() -> String {
        r#"
[app]
registry = "ghcr.io/test-org"

[[projects]]
name = "Test Project"
slug = "test-project"

[projects.code]
url = "https://github.com/test-org/test-project"
branch = "main"

[[projects.image]]
repository = "test-org/test-project"
location = "Dockerfile"
tag = "latest"

[projects.deployments]
namespace = "test-namespace"
resources = ["deployment/test-project"]
"#
        .to_string()
    }

    #[test]
    fn test_load_from_str_valid() {
        let config_str = valid_config();
        let result = load_from_str(&config_str);
        assert!(result.is_ok(), "Valid config should load successfully");

        let config = result.unwrap();
        assert_eq!(config.app.registry, "ghcr.io/test-org");
        assert_eq!(config.projects.len(), 1);
        assert!(config.projects.contains_key("test-project"));
    }

    #[test]
    fn test_load_from_str_empty_registry() {
        let config_str = r#"
[app]
registry = ""

[[projects]]
name = "Test Project"
slug = "test-project"

[projects.code]
url = "https://github.com/test-org/test-project"
branch = "main"

[[projects.image]]
repository = "test-org/test-project"
location = "Dockerfile"
tag = "latest"

[projects.deployments]
namespace = "test-namespace"
resources = ["deployment/test-project"]
"#;
        let result = load_from_str(config_str);
        assert!(result.is_err(), "Empty registry should return an error");
        let err_msg = result.unwrap_err();
        assert!(
            err_msg.contains("registry"),
            "Error should mention registry, got: {}",
            err_msg
        );
    }

    #[test]
    fn test_load_from_str_whitespace_registry() {
        let config_str = r#"
[app]
registry = "   "

[[projects]]
name = "Test Project"
slug = "test-project"

[projects.code]
url = "https://github.com/test-org/test-project"
branch = "main"

[[projects.image]]
repository = "test-org/test-project"
location = "Dockerfile"
tag = "latest"

[projects.deployments]
namespace = "test-namespace"
resources = ["deployment/test-project"]
"#;
        let result = load_from_str(config_str);
        assert!(
            result.is_err(),
            "Whitespace-only registry should return an error"
        );
        let err_msg = result.unwrap_err();
        assert!(
            err_msg.contains("registry"),
            "Error should mention registry, got: {}",
            err_msg
        );
    }

    #[test]
    fn test_load_from_str_malformed_toml() {
        let config_str = r#"
[app
registry = "ghcr.io/test-org"
"#;
        let result = load_from_str(config_str);
        assert!(result.is_err(), "Malformed TOML should return an error");
        let err_msg = result.unwrap_err();
        assert!(
            err_msg.contains("parse"),
            "Error should mention parsing, got: {}",
            err_msg
        );
    }

    #[test]
    fn test_load_from_str_duplicate_slugs() {
        let config_str = r#"
[app]
registry = "ghcr.io/test-org"

[[projects]]
name = "Project One"
slug = "duplicate-slug"

[projects.code]
url = "https://github.com/test-org/project-one"
branch = "main"

[[projects.image]]
repository = "test-org/project-one"
location = "Dockerfile"
tag = "latest"

[projects.deployments]
namespace = "test-namespace"
resources = ["deployment/project-one"]

[[projects]]
name = "Project Two"
slug = "duplicate-slug"

[projects.code]
url = "https://github.com/test-org/project-two"
branch = "main"

[[projects.image]]
repository = "test-org/project-two"
location = "Dockerfile"
tag = "latest"

[projects.deployments]
namespace = "test-namespace"
resources = ["deployment/project-two"]
"#;
        let result = load_from_str(config_str);
        assert!(result.is_ok(), "Config with duplicate slugs should load");

        let config = result.unwrap();
        assert_eq!(config.projects.len(), 1);
        let project = config.projects.get("duplicate-slug").unwrap();
        // Fields are private to the project module; Debug shows which entry survived.
        let shown = format!("{project:?}");
        assert!(
            shown.contains("Project Two") && !shown.contains("Project One"),
            "Last project should overwrite first: {shown}"
        );
    }
}
