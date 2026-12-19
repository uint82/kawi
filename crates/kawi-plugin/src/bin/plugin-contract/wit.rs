use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use wasmtime::component::wit_parser::{
    InterfaceId, Package, PackageId, Resolve, TypeDefKind, World, WorldId, WorldItem,
};

const WORLD_NAMES: [&str; 3] = ["host", "guest", "callbacks"];
const EVENT_VARIANTS: [(&str, &str); 2] =
    [("types", "event"), ("callback-handler", "callback-event")];

pub(crate) struct WitContract {
    pub(crate) package_id: String,
    pub(crate) interface_ids: BTreeMap<String, String>,
    pub(crate) importable_interfaces: BTreeSet<String>,
    pub(crate) host_functions: BTreeSet<String>,
    pub(crate) event_cases: BTreeSet<String>,
}

pub(crate) fn load(path: &Path) -> Result<WitContract> {
    let mut resolve = Resolve::default();
    let (package_id, _) = resolve
        .push_path(path)
        .with_context(|| format!("failed to parse WIT at {}", path.display()))?;
    let package = &resolve.packages[package_id];
    let package_id_text = package.name.to_string();
    let interface_ids = collect_interface_ids(package);
    let host_functions =
        collect_host_functions(&resolve, select_world(&resolve, package_id, "host")?)?;
    let exported = collect_exports(&resolve, &select_worlds(&resolve, package_id)?)?;
    let importable_interfaces = package
        .interfaces
        .keys()
        .filter(|name| !exported.contains(*name))
        .cloned()
        .collect();
    let event_cases = collect_event_cases(&resolve, package)?;
    Ok(WitContract {
        package_id: package_id_text,
        interface_ids,
        importable_interfaces,
        host_functions,
        event_cases,
    })
}

fn collect_interface_ids(package: &Package) -> BTreeMap<String, String> {
    package
        .interfaces
        .keys()
        .map(|name| (name.clone(), package.name.interface_id(name)))
        .collect()
}

fn select_worlds(resolve: &Resolve, package_id: PackageId) -> Result<Vec<WorldId>> {
    WORLD_NAMES
        .iter()
        .map(|name| select_world(resolve, package_id, name))
        .collect()
}

fn select_world(resolve: &Resolve, package_id: PackageId, name: &str) -> Result<WorldId> {
    resolve
        .select_world(&[package_id], Some(name))
        .with_context(|| format!("failed to select WIT world `{name}`"))
}

fn collect_host_functions(resolve: &Resolve, world_id: WorldId) -> Result<BTreeSet<String>> {
    let world = &resolve.worlds[world_id];
    let mut functions = BTreeSet::new();
    for item in world.imports.values() {
        match item {
            WorldItem::Interface { id, .. } => {
                collect_interface_functions(resolve, *id, &mut functions)?;
            }
            WorldItem::Function(function) => {
                bail!(
                    "host world imports freestanding function `{}`",
                    function.name
                );
            }
            _ => bail!("host world imports an unsupported item"),
        }
    }
    Ok(functions)
}

fn collect_interface_functions(
    resolve: &Resolve,
    interface_id: InterfaceId,
    functions: &mut BTreeSet<String>,
) -> Result<()> {
    let interface = &resolve.interfaces[interface_id];
    let name = interface
        .name
        .as_deref()
        .ok_or_else(|| anyhow!("host world imports an inline interface"))?;
    for function in interface.functions.keys() {
        functions.insert(format!("{name}.{function}"));
    }
    Ok(())
}

fn collect_exports(resolve: &Resolve, worlds: &[WorldId]) -> Result<BTreeSet<String>> {
    let mut exports = BTreeSet::new();
    for world_id in worlds {
        collect_world_exports(resolve, &resolve.worlds[*world_id], &mut exports)?;
    }
    Ok(exports)
}

fn collect_world_exports(
    resolve: &Resolve,
    world: &World,
    exports: &mut BTreeSet<String>,
) -> Result<()> {
    for item in world.exports.values() {
        match item {
            WorldItem::Interface { id, .. } => {
                let name = resolve.interfaces[*id]
                    .name
                    .clone()
                    .ok_or_else(|| anyhow!("world `{}` exports an inline interface", world.name))?;
                exports.insert(name);
            }
            WorldItem::Function(function) => {
                bail!(
                    "world `{}` exports freestanding function `{}`",
                    world.name,
                    function.name
                );
            }
            _ => bail!("world `{}` exports an unsupported item", world.name),
        }
    }
    Ok(())
}

fn collect_event_cases(resolve: &Resolve, package: &Package) -> Result<BTreeSet<String>> {
    let mut cases = BTreeSet::new();
    for (interface_name, type_name) in EVENT_VARIANTS {
        let interface_id = *package
            .interfaces
            .get(interface_name)
            .ok_or_else(|| anyhow!("missing WIT interface `{interface_name}`"))?;
        for case in variant_cases(resolve, interface_id, interface_name, type_name)? {
            cases.insert(format!("{interface_name}.{type_name}.{case}"));
        }
    }
    Ok(cases)
}

fn variant_cases(
    resolve: &Resolve,
    interface_id: InterfaceId,
    interface_name: &str,
    type_name: &str,
) -> Result<Vec<String>> {
    let type_id = *resolve.interfaces[interface_id]
        .types
        .get(type_name)
        .ok_or_else(|| anyhow!("missing WIT type `{interface_name}.{type_name}`"))?;
    let TypeDefKind::Variant(variant) = &resolve.types[type_id].kind else {
        bail!("WIT type `{interface_name}.{type_name}` is not a variant");
    };
    Ok(variant.cases.iter().map(|case| case.name.clone()).collect())
}
