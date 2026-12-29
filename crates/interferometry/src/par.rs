//! Row-wise parallelism whose result does not depend on the thread count.

/// Calls `f(row_index, row)` for every `width`-long row of `data`.
pub fn rows<T: Send>(data: &mut [T], width: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    if width == 0 || data.is_empty() {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let per_thread = (data.len() / width).div_ceil(threads).max(1);
        std::thread::scope(|scope| {
            for (k, chunk) in data.chunks_mut(per_thread * width).enumerate() {
                let f = &f;
                scope.spawn(move || {
                    for (i, row) in chunk.chunks_mut(width).enumerate() {
                        f(k * per_thread + i, row);
                    }
                });
            }
        });
    }
    #[cfg(target_arch = "wasm32")]
    for (i, row) in data.chunks_mut(width).enumerate() {
        f(i, row);
    }
}
