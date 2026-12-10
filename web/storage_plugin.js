"use strict";

(function () {
    const encoder = new TextEncoder();
    const decoder = new TextDecoder();

    function readStr(ptr, len) {
        return decoder.decode(new Uint8Array(wasm_memory.buffer, ptr, len));
    }

    function ironbanner_storage_set(key_ptr, key_len, val_ptr, val_len) {
        try {
            const key = readStr(key_ptr, key_len);
            const val = readStr(val_ptr, val_len);
            window.localStorage.setItem(key, val);
        } catch (_) {}
    }

    function ironbanner_storage_get_len(key_ptr, key_len) {
        try {
            const key = readStr(key_ptr, key_len);
            const val = window.localStorage.getItem(key);
            if (val === null) return -1;
            return encoder.encode(val).length;
        } catch (_) {
            return -1;
        }
    }

    function ironbanner_storage_get_copy(key_ptr, key_len, out_ptr, out_cap) {
        try {
            const key = readStr(key_ptr, key_len);
            const val = window.localStorage.getItem(key);
            if (val === null) return -1;
            const bytes = encoder.encode(val);
            const n = Math.min(bytes.length, out_cap);
            new Uint8Array(wasm_memory.buffer, out_ptr, n).set(bytes.subarray(0, n));
            return n;
        } catch (_) {
            return -1;
        }
    }

    miniquad_add_plugin({
        version: 1,
        name: "ironbanner_storage",
        register_plugin: function (importObject) {
            importObject.env.ironbanner_storage_set = ironbanner_storage_set;
            importObject.env.ironbanner_storage_get_len = ironbanner_storage_get_len;
            importObject.env.ironbanner_storage_get_copy = ironbanner_storage_get_copy;
        }
    });
})();
