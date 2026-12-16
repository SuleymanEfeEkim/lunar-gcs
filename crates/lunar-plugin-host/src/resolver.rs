//! Dependency resolver, cycle detection (DFS), and topological sort (Kahn) (SPEC 4.4).

use std::collections::{HashMap, HashSet, VecDeque};

use semver::{Version, VersionReq};

use crate::manifest::PluginManifest;
use crate::state::PluginState;

/// Result of resolving a collection of plugins.
#[derive(Debug, Clone)]
pub struct ResolutionResult {
    /// Resolved states for each plugin id.
    pub states: HashMap<String, PluginState>,
    /// Topological start order (Kahn) for plugins that are Ready/Running.
    pub start_order: Vec<String>,
    /// Direct dependencies map: plugin_id -> set of dependency plugin_ids.
    pub direct_dependencies: HashMap<String, Vec<String>>,
    /// Reverse dependencies (dependents) map: plugin_id -> set of plugins depending on it.
    pub dependents: HashMap<String, Vec<String>>,
}

/// Resolves dependencies, detects cycles, and determines states and startup order.
pub fn resolve_plugins(
    manifests: &HashMap<String, PluginManifest>,
    enabled_map: &HashMap<String, bool>,
    runtime_overrides: &HashMap<String, PluginState>,
) -> ResolutionResult {
    let mut states: HashMap<String, PluginState> = HashMap::new();
    let mut direct_dependencies: HashMap<String, Vec<String>> = HashMap::new();
    let mut dependents: HashMap<String, Vec<String>> = HashMap::new();

    // Map capability -> list of plugin IDs that provide it
    let mut capability_providers: HashMap<String, Vec<String>> = HashMap::new();
    for (id, manifest) in manifests {
        for cap in &manifest.plugin.capabilities {
            capability_providers
                .entry(cap.clone())
                .or_default()
                .push(id.clone());
        }
        direct_dependencies.insert(id.clone(), Vec::new());
        dependents.insert(id.clone(), Vec::new());
    }

    // 1. Initial filter: Check enabled status and runtime overrides (e.g. Crashed)
    for (id, manifest) in manifests {
        let is_enabled = enabled_map.get(id).copied().unwrap_or(true);
        if !is_enabled {
            states.insert(id.clone(), PluginState::Disabled);
            continue;
        }

        if let Some(override_state) = runtime_overrides.get(id) {
            states.insert(id.clone(), override_state.clone());
            continue;
        }

        // Validate manifest version again
        if Version::parse(&manifest.plugin.version).is_err() {
            states.insert(
                id.clone(),
                PluginState::Error(
                    lunar_core::lang::pick("Geçersiz eklenti sürümü", "Invalid plugin version")
                        .to_string(),
                ),
            );
        }
    }

    // 2. Resolve named dependencies and capabilities
    for (id, manifest) in manifests {
        if states.get(id) == Some(&PluginState::Disabled) {
            continue;
        }
        if matches!(states.get(id), Some(PluginState::Error(_))) {
            continue;
        }

        let mut missing: Vec<String> = Vec::new();
        let mut resolved_deps: Vec<String> = Vec::new();

        // (a) Named dependencies
        for (dep_name, dep_spec) in &manifest.dependencies {
            let is_optional = dep_spec.is_optional();
            let cap_req = dep_spec.capability();
            let ver_req_str = dep_spec.version_req();

            if let Some(target_manifest) = manifests.get(dep_name) {
                // Check if target is enabled
                let target_enabled = enabled_map.get(dep_name).copied().unwrap_or(true);
                if !target_enabled {
                    if !is_optional {
                        missing.push(if lunar_core::lang::is_english() {
                            format!("{dep_name} (disabled)")
                        } else {
                            format!("{dep_name} (devre dışı)")
                        });
                    }
                    continue;
                }

                // Check version requirement
                if let Some(req_str) = ver_req_str {
                    match (
                        VersionReq::parse(req_str),
                        Version::parse(&target_manifest.plugin.version),
                    ) {
                        (Ok(req), Ok(ver)) => {
                            if !req.matches(&ver) {
                                if !is_optional {
                                    missing.push(if lunar_core::lang::is_english() {
                                        format!(
                                            "{dep_name} (version mismatch: {ver} does not match {req_str})"
                                        )
                                    } else {
                                        format!(
                                            "{dep_name} (sürüm uyumsuz: {ver} uymuyor {req_str})"
                                        )
                                    });
                                }
                                continue;
                            }
                        }
                        _ => {
                            if !is_optional {
                                missing.push(if lunar_core::lang::is_english() {
                                    format!("{dep_name} (version error)")
                                } else {
                                    format!("{dep_name} (sürüm hatası)")
                                });
                            }
                            continue;
                        }
                    }
                }

                resolved_deps.push(dep_name.clone());
            } else if let Some(cap) = cap_req {
                // Resolve by capability
                let matching_provider = capability_providers.get(cap).and_then(|providers| {
                    providers
                        .iter()
                        .find(|p_id| enabled_map.get(*p_id).copied().unwrap_or(true))
                });

                if let Some(provider_id) = matching_provider {
                    resolved_deps.push(provider_id.clone());
                } else if !is_optional {
                    missing.push(if lunar_core::lang::is_english() {
                        format!("capability: {cap} (no provider)")
                    } else {
                        format!("yetenek: {cap} (sağlayıcı yok)")
                    });
                }
            } else if !is_optional {
                missing.push(if lunar_core::lang::is_english() {
                    format!("{dep_name} (not installed)")
                } else {
                    format!("{dep_name} (kurulu değil)")
                });
            }
        }

        // (b) Capabilities in `requires.capabilities`
        for cap in &manifest.requires.capabilities {
            let matching_provider = capability_providers.get(cap).and_then(|providers| {
                providers
                    .iter()
                    .find(|p_id| enabled_map.get(*p_id).copied().unwrap_or(true))
            });

            if let Some(provider_id) = matching_provider {
                if !resolved_deps.contains(provider_id) {
                    resolved_deps.push(provider_id.clone());
                }
            } else {
                missing.push(if lunar_core::lang::is_english() {
                    format!("capability: {cap} (no provider)")
                } else {
                    format!("yetenek: {cap} (sağlayıcı yok)")
                });
            }
        }

        if !missing.is_empty() {
            states.insert(id.clone(), PluginState::MissingDeps(missing));
        } else {
            direct_dependencies.insert(id.clone(), resolved_deps.clone());
            for dep in resolved_deps {
                dependents.entry(dep).or_default().push(id.clone());
            }
        }
    }

    // 3. Cycle Detection using Depth-First Search (DFS)
    // 0 = unvisited, 1 = visiting (in path), 2 = visited
    let mut visit_state: HashMap<String, u8> = HashMap::new();
    let mut path: Vec<String> = Vec::new();
    let mut cyclic_plugins: HashSet<String> = HashSet::new();

    fn dfs_cycle(
        node: &str,
        adj: &HashMap<String, Vec<String>>,
        visit_state: &mut HashMap<String, u8>,
        path: &mut Vec<String>,
        cyclic_plugins: &mut HashSet<String>,
    ) {
        visit_state.insert(node.to_string(), 1);
        path.push(node.to_string());

        if let Some(neighbors) = adj.get(node) {
            for neighbor in neighbors {
                let st = visit_state.get(neighbor).copied().unwrap_or(0);
                if st == 1 {
                    // Cycle detected! Collect all nodes in path from neighbor onwards
                    if let Some(idx) = path.iter().position(|p| p == neighbor) {
                        for c in &path[idx..] {
                            cyclic_plugins.insert(c.clone());
                        }
                    }
                } else if st == 0 {
                    dfs_cycle(neighbor, adj, visit_state, path, cyclic_plugins);
                }
            }
        }

        path.pop();
        visit_state.insert(node.to_string(), 2);
    }

    for id in manifests.keys() {
        if visit_state.get(id).copied().unwrap_or(0) == 0 {
            dfs_cycle(
                id,
                &direct_dependencies,
                &mut visit_state,
                &mut path,
                &mut cyclic_plugins,
            );
        }
    }

    for id in &cyclic_plugins {
        states.insert(
            id.clone(),
            PluginState::Error(
                lunar_core::lang::pick(
                    "Döngüsel bağımlılık tespit edildi",
                    "Circular dependency detected",
                )
                .to_string(),
            ),
        );
    }

    // 4. Propagate crashes / missing deps to dependents (Waiting state)
    // If a dependency is Crashed, Waiting, MissingDeps, or Error -> dependent becomes Waiting
    let mut changed = true;
    while changed {
        changed = false;
        for (id, deps) in &direct_dependencies {
            if states.get(id) == Some(&PluginState::Disabled)
                || matches!(states.get(id), Some(PluginState::Error(_)))
                || matches!(states.get(id), Some(PluginState::MissingDeps(_)))
                || matches!(states.get(id), Some(PluginState::Crashed(_)))
            {
                continue;
            }

            let mut blocked_by = Vec::new();
            for dep in deps {
                match states.get(dep) {
                    Some(PluginState::Crashed(reason)) => {
                        blocked_by.push(if lunar_core::lang::is_english() {
                            format!("{dep} (crashed: {reason})")
                        } else {
                            format!("{dep} (çöktü: {reason})")
                        });
                    }
                    Some(PluginState::Waiting(_)) => {
                        blocked_by.push(if lunar_core::lang::is_english() {
                            format!("{dep} (waiting for dependency)")
                        } else {
                            format!("{dep} (bağımlılık bekliyor)")
                        });
                    }
                    Some(PluginState::MissingDeps(_)) => {
                        blocked_by.push(if lunar_core::lang::is_english() {
                            format!("{dep} (missing dependency)")
                        } else {
                            format!("{dep} (eksik bağımlılık)")
                        });
                    }
                    Some(PluginState::Error(err)) => {
                        blocked_by.push(if lunar_core::lang::is_english() {
                            format!("{dep} (error: {err})")
                        } else {
                            format!("{dep} (hata: {err})")
                        });
                    }
                    Some(PluginState::Disabled) => {
                        blocked_by.push(if lunar_core::lang::is_english() {
                            format!("{dep} (disabled)")
                        } else {
                            format!("{dep} (devre dışı)")
                        });
                    }
                    _ => {}
                }
            }

            if !blocked_by.is_empty() {
                let new_state = PluginState::Waiting(blocked_by);
                if states.get(id) != Some(&new_state) {
                    states.insert(id.clone(), new_state);
                    changed = true;
                }
            } else if !states.contains_key(id) {
                states.insert(id.clone(), PluginState::Ready);
                changed = true;
            }
        }
    }

    // Default remaining active plugins to Ready
    for id in manifests.keys() {
        states.entry(id.clone()).or_insert(PluginState::Ready);
    }

    // 5. Kahn's algorithm for topological ordering
    // In our graph: A depends on B means B must be started BEFORE A.
    // Kahn graph: Edge B -> A (B starts before A).
    // In-degree of A = number of dependencies B that must start before A.
    let eligible_plugins: HashSet<String> = states
        .iter()
        .filter_map(|(id, st)| {
            if matches!(st, PluginState::Ready | PluginState::Running) {
                Some(id.clone())
            } else {
                None
            }
        })
        .collect();

    let mut in_degree: HashMap<String, usize> = HashMap::new();
    let mut out_edges: HashMap<String, Vec<String>> = HashMap::new();

    for id in &eligible_plugins {
        in_degree.insert(id.clone(), 0);
        out_edges.insert(id.clone(), Vec::new());
    }

    for (id, deps) in &direct_dependencies {
        if !eligible_plugins.contains(id) {
            continue;
        }
        for dep in deps {
            if eligible_plugins.contains(dep) {
                *in_degree.entry(id.clone()).or_insert(0) += 1;
                out_edges.entry(dep.clone()).or_default().push(id.clone());
            }
        }
    }

    let mut queue: VecDeque<String> = in_degree
        .iter()
        .filter_map(|(id, &deg)| if deg == 0 { Some(id.clone()) } else { None })
        .collect();

    // Deterministic sort for queue
    let mut start_order = Vec::new();
    while let Some(u) = queue.pop_front() {
        start_order.push(u.clone());
        if let Some(neighbors) = out_edges.get(&u) {
            for v in neighbors {
                if let Some(deg) = in_degree.get_mut(v) {
                    *deg -= 1;
                    if *deg == 0 {
                        queue.push_back(v.clone());
                    }
                }
            }
        }
    }

    ResolutionResult {
        states,
        start_order,
        direct_dependencies,
        dependents,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_manifest(id: &str, ver: &str, caps: &[&str]) -> PluginManifest {
        PluginManifest {
            plugin: crate::manifest::PluginMeta {
                id: id.to_string(),
                name: id.to_string(),
                version: ver.to_string(),
                description: String::new(),
                authors: Vec::new(),
                capabilities: caps.iter().map(|s| s.to_string()).collect(),
                permissions: Vec::new(),
            },
            dependencies: HashMap::new(),
            requires: crate::manifest::PluginRequires::default(),
            permissions: Vec::new(),
            entrypoint: None,
        }
    }

    #[test]
    fn test_chain_dependencies() {
        // A -> B -> C (A depends on B, B depends on C)
        let mut manifests = HashMap::new();
        let mut m_a = create_manifest("a", "1.0.0", &[]);
        m_a.dependencies.insert(
            "b".to_string(),
            crate::manifest::DependencySpec::Simple(">=1.0.0".to_string()),
        );

        let mut m_b = create_manifest("b", "1.0.0", &[]);
        m_b.dependencies.insert(
            "c".to_string(),
            crate::manifest::DependencySpec::Simple(">=1.0.0".to_string()),
        );

        let m_c = create_manifest("c", "1.0.0", &[]);

        manifests.insert("a".to_string(), m_a);
        manifests.insert("b".to_string(), m_b);
        manifests.insert("c".to_string(), m_c);

        let res = resolve_plugins(&manifests, &HashMap::new(), &HashMap::new());
        assert_eq!(res.states["a"], PluginState::Ready);
        assert_eq!(res.states["b"], PluginState::Ready);
        assert_eq!(res.states["c"], PluginState::Ready);

        // Topological order must start c, then b, then a
        assert_eq!(res.start_order, vec!["c", "b", "a"]);
    }

    #[test]
    fn test_diamond_dependencies() {
        // Diamond: D depends on B and C; B and C depend on A
        // Startup order must have A first, then B and C, then D.
        let mut manifests = HashMap::new();
        let m_a = create_manifest("a", "1.0.0", &[]);

        let mut m_b = create_manifest("b", "1.0.0", &[]);
        m_b.dependencies.insert(
            "a".to_string(),
            crate::manifest::DependencySpec::Simple("1.0.0".to_string()),
        );

        let mut m_c = create_manifest("c", "1.0.0", &[]);
        m_c.dependencies.insert(
            "a".to_string(),
            crate::manifest::DependencySpec::Simple("1.0.0".to_string()),
        );

        let mut m_d = create_manifest("d", "1.0.0", &[]);
        m_d.dependencies.insert(
            "b".to_string(),
            crate::manifest::DependencySpec::Simple("1.0.0".to_string()),
        );
        m_d.dependencies.insert(
            "c".to_string(),
            crate::manifest::DependencySpec::Simple("1.0.0".to_string()),
        );

        manifests.insert("a".to_string(), m_a);
        manifests.insert("b".to_string(), m_b);
        manifests.insert("c".to_string(), m_c);
        manifests.insert("d".to_string(), m_d);

        let res = resolve_plugins(&manifests, &HashMap::new(), &HashMap::new());
        assert_eq!(res.states["a"], PluginState::Ready);
        assert_eq!(res.states["b"], PluginState::Ready);
        assert_eq!(res.states["c"], PluginState::Ready);
        assert_eq!(res.states["d"], PluginState::Ready);

        // A must be first, D must be last
        assert_eq!(res.start_order.first().unwrap(), "a");
        assert_eq!(res.start_order.last().unwrap(), "d");
    }

    #[test]
    fn test_cycle_detection() {
        // Cycle: A -> B -> C -> A
        let mut manifests = HashMap::new();
        let mut m_a = create_manifest("a", "1.0.0", &[]);
        m_a.dependencies.insert(
            "b".to_string(),
            crate::manifest::DependencySpec::Simple("1.0.0".to_string()),
        );

        let mut m_b = create_manifest("b", "1.0.0", &[]);
        m_b.dependencies.insert(
            "c".to_string(),
            crate::manifest::DependencySpec::Simple("1.0.0".to_string()),
        );

        let mut m_c = create_manifest("c", "1.0.0", &[]);
        m_c.dependencies.insert(
            "a".to_string(),
            crate::manifest::DependencySpec::Simple("1.0.0".to_string()),
        );

        manifests.insert("a".to_string(), m_a);
        manifests.insert("b".to_string(), m_b);
        manifests.insert("c".to_string(), m_c);

        let res = resolve_plugins(&manifests, &HashMap::new(), &HashMap::new());
        assert!(matches!(res.states["a"], PluginState::Error(_)));
        assert!(matches!(res.states["b"], PluginState::Error(_)));
        assert!(matches!(res.states["c"], PluginState::Error(_)));
        assert!(res.start_order.is_empty());
    }

    #[test]
    fn test_version_mismatch() {
        // A requires B >= 2.0.0, but B is 1.0.0
        let mut manifests = HashMap::new();
        let mut m_a = create_manifest("a", "1.0.0", &[]);
        m_a.dependencies.insert(
            "b".to_string(),
            crate::manifest::DependencySpec::Simple(">=2.0.0".to_string()),
        );

        let m_b = create_manifest("b", "1.0.0", &[]);

        manifests.insert("a".to_string(), m_a);
        manifests.insert("b".to_string(), m_b);

        let res = resolve_plugins(&manifests, &HashMap::new(), &HashMap::new());
        assert!(matches!(res.states["a"], PluginState::MissingDeps(_)));
        assert_eq!(res.states["b"], PluginState::Ready);
    }

    #[test]
    fn test_capability_resolution() {
        // B requires capability "demo-source", A provides capability "demo-source"
        let mut manifests = HashMap::new();
        let m_a = create_manifest("ornek-a", "0.1.0", &["demo-source"]);

        let mut m_b = create_manifest("ornek-b", "0.1.0", &[]);
        m_b.requires.capabilities.push("demo-source".to_string());

        manifests.insert("ornek-a".to_string(), m_a);
        manifests.insert("ornek-b".to_string(), m_b);

        let res = resolve_plugins(&manifests, &HashMap::new(), &HashMap::new());
        assert_eq!(res.states["ornek-a"], PluginState::Ready);
        assert_eq!(res.states["ornek-b"], PluginState::Ready);
        assert_eq!(res.start_order, vec!["ornek-a", "ornek-b"]);
    }

    #[test]
    fn test_optional_missing_does_not_fail() {
        // A has an optional dependency on X (which does not exist)
        let mut manifests = HashMap::new();
        let mut m_a = create_manifest("a", "1.0.0", &[]);
        m_a.dependencies.insert(
            "x".to_string(),
            crate::manifest::DependencySpec::Detailed {
                version: Some("1.0.0".to_string()),
                capability: None,
                optional: true,
            },
        );

        manifests.insert("a".to_string(), m_a);

        let res = resolve_plugins(&manifests, &HashMap::new(), &HashMap::new());
        assert_eq!(res.states["a"], PluginState::Ready);
    }

    #[test]
    fn test_dependency_crash_transitions_dependents_to_waiting() {
        // B depends on A. A is Crashed via runtime overrides.
        let mut manifests = HashMap::new();
        let m_a = create_manifest("a", "1.0.0", &[]);
        let mut m_b = create_manifest("b", "1.0.0", &[]);
        m_b.dependencies.insert(
            "a".to_string(),
            crate::manifest::DependencySpec::Simple("1.0.0".to_string()),
        );

        manifests.insert("a".to_string(), m_a);
        manifests.insert("b".to_string(), m_b);

        let mut overrides = HashMap::new();
        overrides.insert(
            "a".to_string(),
            PluginState::Crashed("Segmentation fault".to_string()),
        );

        let res = resolve_plugins(&manifests, &HashMap::new(), &overrides);
        assert!(matches!(res.states["a"], PluginState::Crashed(_)));
        assert!(matches!(res.states["b"], PluginState::Waiting(_)));
    }
}
