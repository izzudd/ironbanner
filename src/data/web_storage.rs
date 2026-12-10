//! Browser `localStorage` bridge for `wasm32-unknown-unknown` builds, backed by
//! `web/storage_plugin.js` registered as a miniquad plugin.

#[cfg(target_arch = "wasm32")]
extern "C" {
    fn ironbanner_storage_set(
        key_ptr: *const u8,
        key_len: usize,
        val_ptr: *const u8,
        val_len: usize,
    );
    fn ironbanner_storage_get_len(key_ptr: *const u8, key_len: usize) -> i32;
    fn ironbanner_storage_get_copy(
        key_ptr: *const u8,
        key_len: usize,
        out_ptr: *mut u8,
        out_cap: usize,
    ) -> i32;
}

#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn ironbanner_storage_crate_version() -> u32 {
    1
}

#[cfg(target_arch = "wasm32")]
pub fn get_item(key: &str) -> Option<String> {
    let len = unsafe { ironbanner_storage_get_len(key.as_ptr(), key.len()) };
    if len < 0 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    let copied = unsafe {
        ironbanner_storage_get_copy(key.as_ptr(), key.len(), buf.as_mut_ptr(), buf.len())
    };
    if copied < 0 {
        return None;
    }
    buf.truncate(copied as usize);
    String::from_utf8(buf).ok()
}

#[cfg(target_arch = "wasm32")]
pub fn set_item(key: &str, value: &str) -> Result<(), String> {
    unsafe {
        ironbanner_storage_set(key.as_ptr(), key.len(), value.as_ptr(), value.len());
    }
    Ok(())
}
