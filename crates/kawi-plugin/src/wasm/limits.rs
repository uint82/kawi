use wasmtime::ResourceLimiter;

use crate::memory::PluginMemory;

const MAX_MEMORY_BYTES: usize = 64 * 1024 * 1024;
const MAX_TABLE_ELEMENTS: usize = 1024 * 1024;
const MAX_INSTANCES: usize = 8;
const MAX_TABLES: usize = 4;
const MAX_MEMORIES: usize = 1;

pub struct WasmLimits {
    memory_bytes: usize,
    table_elements: usize,
    plugin_memory: PluginMemory,
}

impl WasmLimits {
    pub fn new(plugin_memory: PluginMemory) -> Self {
        Self {
            memory_bytes: 0,
            table_elements: 0,
            plugin_memory,
        }
    }
}

impl Default for WasmLimits {
    fn default() -> Self {
        Self::new(PluginMemory::new())
    }
}

impl ResourceLimiter for WasmLimits {
    fn instances(&self) -> usize {
        MAX_INSTANCES
    }

    fn tables(&self) -> usize {
        MAX_TABLES
    }

    fn memories(&self) -> usize {
        MAX_MEMORIES
    }

    fn memory_growing(
        &mut self,
        _current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let allowed =
            desired <= MAX_MEMORY_BYTES && maximum.is_none_or(|maximum| desired <= maximum);
        if allowed {
            self.memory_bytes = desired;
            self.plugin_memory.record_guest(desired);
        }
        Ok(allowed)
    }

    fn table_growing(
        &mut self,
        _current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let allowed =
            desired <= MAX_TABLE_ELEMENTS && maximum.is_none_or(|maximum| desired <= maximum);
        if allowed {
            self.table_elements = desired;
        }
        Ok(allowed)
    }
}

#[cfg(test)]
mod tests {
    use wasmtime::{Engine, Instance, Module, Store};

    use super::*;

    fn new_store(engine: &Engine) -> Store<WasmLimits> {
        let mut store = Store::new(engine, WasmLimits::default());
        store.limiter(|limits| limits);
        store
    }

    fn module(engine: &Engine, wat: &str) -> Module {
        Module::new(engine, wat).unwrap()
    }

    fn instantiate(store: &mut Store<WasmLimits>, module: &Module, count: usize) {
        for _ in 0..count {
            Instance::new(&mut *store, module, &[]).unwrap();
        }
    }

    fn assert_limit_error(result: wasmtime::Result<Instance>, resource: &str, count: usize) {
        let message = result.unwrap_err().to_string();
        let expected = format!("resource limit exceeded: {resource} count too high at {count}");
        assert!(message.contains(&expected), "{message}");
    }

    #[test]
    fn rejects_memory_above_the_limit() {
        let mut limits = WasmLimits::default();
        assert!(!limits
            .memory_growing(0, MAX_MEMORY_BYTES + 1, None)
            .unwrap());
        assert!(limits.memory_growing(0, MAX_MEMORY_BYTES, None).unwrap());
    }

    #[test]
    fn rejects_tables_above_the_limit() {
        let mut limits = WasmLimits::default();
        assert!(!limits
            .table_growing(0, MAX_TABLE_ELEMENTS + 1, None)
            .unwrap());
        assert!(limits.table_growing(0, MAX_TABLE_ELEMENTS, None).unwrap());
    }

    #[test]
    fn accepts_exactly_the_instance_limit() {
        let engine = Engine::default();
        let mut store = new_store(&engine);
        let module = module(&engine, "(module)");
        instantiate(&mut store, &module, MAX_INSTANCES);
    }

    #[test]
    fn rejects_instances_above_the_limit() {
        let engine = Engine::default();
        let mut store = new_store(&engine);
        let module = module(&engine, "(module)");
        instantiate(&mut store, &module, MAX_INSTANCES);
        let result = Instance::new(&mut store, &module, &[]);
        assert_limit_error(result, "instance", MAX_INSTANCES + 1);
    }

    #[test]
    fn accepts_exactly_the_memory_limit() {
        let engine = Engine::default();
        let mut store = new_store(&engine);
        let module = module(&engine, "(module (memory 1))");
        instantiate(&mut store, &module, MAX_MEMORIES);
    }

    #[test]
    fn rejects_memories_above_the_limit() {
        let engine = Engine::default();
        let mut store = new_store(&engine);
        let module = module(&engine, "(module (memory 1))");
        instantiate(&mut store, &module, MAX_MEMORIES);
        let result = Instance::new(&mut store, &module, &[]);
        assert_limit_error(result, "memory", MAX_MEMORIES + 1);
    }

    #[test]
    fn accepts_exactly_the_table_limit() {
        let engine = Engine::default();
        let mut store = new_store(&engine);
        let module = module(&engine, "(module (table 1 funcref))");
        instantiate(&mut store, &module, MAX_TABLES);
    }

    #[test]
    fn rejects_tables_above_the_aggregate_limit() {
        let engine = Engine::default();
        let mut store = new_store(&engine);
        let module = module(&engine, "(module (table 1 funcref))");
        instantiate(&mut store, &module, MAX_TABLES);
        let result = Instance::new(&mut store, &module, &[]);
        assert_limit_error(result, "table", MAX_TABLES + 1);
    }

    #[test]
    fn records_the_guest_memory_peak() {
        let memory = PluginMemory::new();
        let mut limits = WasmLimits::new(memory.clone());
        assert!(limits.memory_growing(0, 65536, None).unwrap());
        assert!(limits.memory_growing(65536, 131072, None).unwrap());
        assert_eq!(memory.stats().guest_bytes, 131072);
    }
}
