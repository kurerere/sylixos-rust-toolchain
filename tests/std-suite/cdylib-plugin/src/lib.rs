use std::collections::HashMap;
use std::sync::Mutex;

static PLUGIN_COUNTER: Mutex<u64> = Mutex::new(10);

#[unsafe(no_mangle)]
pub extern "C" fn plugin_compute(a: u64, b: u64) -> u64 {
    let mut guard = PLUGIN_COUNTER.lock().unwrap();
    *guard += a + b;
    let mut map = HashMap::new();
    map.insert("sum", *guard);
    *map.get("sum").unwrap()
}

#[unsafe(no_mangle)]
pub extern "C" fn plugin_tls_check(val: u32) -> u32 {
    std::thread_local! {
        static SLOT: std::cell::Cell<u32> = const { std::cell::Cell::new(0x100) };
    }
    SLOT.with(|c| {
        c.set(c.get() + val);
        c.get()
    })
}
