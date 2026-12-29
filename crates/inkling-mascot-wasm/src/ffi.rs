#![allow(
    unsafe_code,
    unreachable_pub,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use std::slice;

use crate::figure::{FigureEngine, FigureExpressionId, FigureLook, FigureStateId};

#[cfg(feature = "wasm-exports")]
inkling_wasm_abi::export_wasm_allocator!();

#[unsafe(no_mangle)]
pub extern "C" fn figure_new(state_id: u32, expr_id: i32) -> *mut FigureEngine {
    let engine = FigureEngine::new(
        FigureStateId::from_u32(state_id),
        FigureExpressionId::from_i32(expr_id),
    );
    Box::into_raw(Box::new(engine))
}

#[unsafe(no_mangle)]
pub extern "C" fn figure_free(ptr: *mut FigureEngine) {
    if !ptr.is_null() {
        unsafe {
            drop(Box::from_raw(ptr));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn figure_set_state(ptr: *mut FigureEngine, state_id: u32, now: f64) {
    if let Some(engine) = unsafe { ptr.as_mut() } {
        engine.set_state(FigureStateId::from_u32(state_id), now);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn figure_set_expression(ptr: *mut FigureEngine, expr_id: i32, now: f64) {
    if let Some(engine) = unsafe { ptr.as_mut() } {
        engine.set_expression(FigureExpressionId::from_i32(expr_id), now);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn figure_set_look(
    ptr: *mut FigureEngine,
    has_look: u32,
    yaw: f64,
    pitch: f64,
    mix: f64,
    wander: f64,
    now: f64,
) {
    if let Some(engine) = unsafe { ptr.as_mut() } {
        let look = if has_look != 0 {
            Some(FigureLook {
                yaw,
                pitch,
                mix,
                wander,
            })
        } else {
            None
        };
        engine.set_look(look, now);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn figure_sample(
    ptr: *const FigureEngine,
    now: f64,
    out_ptr: *mut f64,
    out_len: usize,
) -> usize {
    let Some(engine) = (unsafe { ptr.as_ref() }) else {
        return 0;
    };
    if out_ptr.is_null() || out_len == 0 {
        return 0;
    }
    let out = unsafe { slice::from_raw_parts_mut(out_ptr, out_len) };
    engine.sample_into_slice(now, out)
}
