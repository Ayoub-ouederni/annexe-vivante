//! The door between the page and the engine: bytes in, bytes out.
//!
//! The page asks for room with `room`, copies its arguments there, calls a function and reads
//! the answer before the next call. Nothing is remembered from one call to the next, so the
//! memory is given back all at once, by `reset`.

use crate::json::Json;
use crate::{edit, explain, view};
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use engine::refusal::Position;

const PAGE: usize = 65_536;

extern "C" {
    /// Where the free memory starts, set by the linker.
    static __heap_base: u8;
}

/// Hands out memory in order and never takes it back. A page has a single thread.
struct Bump(UnsafeCell<usize>);

unsafe impl Sync for Bump {}

unsafe impl GlobalAlloc for Bump {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let next = &mut *self.0.get();
        if *next == 0 {
            *next = core::ptr::addr_of!(__heap_base) as usize;
        }
        let start = (*next + layout.align() - 1) & !(layout.align() - 1);
        let end = start + layout.size();
        let available = core::arch::wasm32::memory_size(0) * PAGE;
        if end > available {
            let missing = (end - available).div_ceil(PAGE);
            if core::arch::wasm32::memory_grow(0, missing) == usize::MAX {
                return core::ptr::null_mut();
            }
        }
        *next = end;
        start as *mut u8
    }

    unsafe fn dealloc(&self, _: *mut u8, _: Layout) {}
}

#[global_allocator]
static MEMORY: Bump = Bump(UnsafeCell::new(0));

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

/// Forgets everything. To be called before each question.
#[no_mangle]
pub extern "C" fn reset() {
    unsafe { *MEMORY.0.get() = 0 }
}

#[no_mangle]
pub extern "C" fn room(length: usize) -> *mut u8 {
    let bytes = alloc::vec![0u8; length].into_boxed_slice();
    alloc::boxed::Box::leak(bytes).as_mut_ptr()
}

unsafe fn argument<'a>(start: *const u8, length: usize) -> &'a [u8] {
    core::slice::from_raw_parts(start, length)
}

unsafe fn amount(start: *const u8, length: usize) -> i128 {
    core::str::from_utf8(argument(start, length)).ok().and_then(|text| text.parse().ok()).unwrap_or(0)
}

/// The place of an answer, then its length, in one number. 0 when there is none.
fn answer(bytes: Option<Vec<u8>>) -> u64 {
    let Some(bytes) = bytes else { return 0 };
    let (start, length) = (bytes.as_ptr() as u64, bytes.len() as u64);
    core::mem::forget(bytes);
    start << 32 | length
}

fn json(value: Option<Json>) -> u64 {
    answer(value.map(|value| value.write()))
}

#[no_mangle]
pub unsafe extern "C" fn read(file: *const u8, length: usize, received: *const u8, digits: usize) -> u64 {
    json(Some(view::read(argument(file, length), amount(received, digits))))
}

#[no_mangle]
pub unsafe extern "C" fn dues(file: *const u8, length: usize, total: *const u8, digits: usize) -> u64 {
    json(view::dues(argument(file, length), amount(total, digits)))
}

#[no_mangle]
pub unsafe extern "C" fn compare(
    old: *const u8,
    old_length: usize,
    new: *const u8,
    new_length: usize,
    total: *const u8,
    digits: usize,
) -> u64 {
    json(view::compare(argument(old, old_length), argument(new, new_length), amount(total, digits)))
}

#[no_mangle]
pub unsafe extern "C" fn explain(file: *const u8, length: usize, line: usize, total: *const u8, digits: usize) -> u64 {
    json(explain::explain(argument(file, length), line, amount(total, digits)))
}

/// `edits` holds one line per cell: sheet, row, column, `typed` or `forged`, and the text,
/// separated by tabs.
#[no_mangle]
pub unsafe extern "C" fn edit(file: *const u8, length: usize, edits: *const u8, edits_length: usize) -> u64 {
    let edits: Option<Vec<edit::Edit>> = argument(edits, edits_length).split(|c| *c == b'\n').map(read_edit).collect();
    answer(edits.and_then(|edits| edit::edit(argument(file, length), &edits)))
}

fn read_edit(line: &[u8]) -> Option<edit::Edit> {
    let mut fields = line.splitn(5, |c| *c == b'\t');
    let mut number = || engine::package::xml::parse_u32(fields.next()?);
    let at = Position { sheet: number()? as u16, row: number()?, column: number()? };
    let (kind, text) = (fields.next()?, fields.next()?.to_vec());
    let entry = if kind == b"forged" { edit::Entry::Forged(text) } else { edit::Entry::Typed(text) };
    Some(edit::Edit { at, entry })
}
