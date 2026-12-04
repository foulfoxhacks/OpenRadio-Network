//! Browser-local adapter. JavaScript fills the input buffers through WebAssembly memory and reads
//! the JSON result before reusing the instance. Each call resizes its buffers within a fixed limit.
use openradio_sdrtrunk::{ParsedAlias, Report, diff, validate};
use serde_json::{Value, json};
use std::cell::RefCell;

const MAX_BYTES: usize = 1024 * 1024;
const MAX_DETAILS: usize = 100;

#[derive(Default)]
struct Buffers {
    files: [Vec<u8>; 2],
    output: Vec<u8>,
}

thread_local! {
    static BUFFERS: RefCell<Buffers> = RefCell::default();
}

#[unsafe(no_mangle)]
pub extern "C" fn reserve_input(slot: usize, size: usize) -> *mut u8 {
    BUFFERS.with_borrow_mut(|buffers| match buffers.files.get_mut(slot) {
        Some(file) if size <= MAX_BYTES => {
            file.resize(size, 0);
            file.as_mut_ptr()
        }
        _ => std::ptr::null_mut(),
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn inspect(compare: bool) -> usize {
    BUFFERS.with_borrow_mut(|buffers| {
        let analyze = |file: &[u8]| std::str::from_utf8(file).map(validate);
        let result = match (
            analyze(&buffers.files[0]),
            compare.then(|| analyze(&buffers.files[1])),
        ) {
            (Ok(first), None) => json!({"first": report(&first)}),
            (Ok(first), Some(Ok(second))) => {
                let changes = (first.ok() && second.ok()).then(|| changes(&first, &second));
                json!({"first": report(&first), "second": report(&second), "changes": changes})
            }
            _ => json!({"error": "Choose UTF-8 encoded XML files."}),
        };
        buffers.output = result.to_string().into_bytes();
        // Retain the result only until JavaScript copies it out. Inputs can be dropped immediately.
        buffers.files = Default::default();
        buffers.output.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn result_pointer() -> *const u8 {
    BUFFERS.with_borrow(|buffers| buffers.output.as_ptr())
}

fn report(r: &Report) -> Value {
    let errors: Vec<_> = r
        .errors
        .iter()
        .take(MAX_DETAILS)
        .map(ToString::to_string)
        .collect();
    json!({"channels": r.channels, "aliases": r.aliases.len(), "errors": errors, "error_count": r.errors.len()})
}

fn changes(old: &Report, new: &Report) -> Value {
    let changes = diff(&old.aliases, &new.aliases);
    let row = |kind: &str, a: &ParsedAlias, name: Option<&str>| {
        json!({"change": kind, "list": a.list, "talkgroup": a.talkgroup,
               "old_name": (kind != "Added").then_some(a.name.as_str()), "new_name": name})
    };
    let rows: Vec<_> = changes
        .added
        .iter()
        .map(|a| row("Added", a, Some(&a.name)))
        .chain(changes.removed.iter().map(|a| row("Removed", a, None)))
        .chain(
            changes
                .renamed
                .iter()
                .map(|(a, name)| row("Renamed", a, Some(name))),
        )
        .take(MAX_DETAILS)
        .collect();
    json!({"added": changes.added.len(), "removed": changes.removed.len(),
           "renamed": changes.renamed.len(), "rows": rows})
}
