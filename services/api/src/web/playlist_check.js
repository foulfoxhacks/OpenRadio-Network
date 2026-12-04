"use strict";

const first = document.getElementById("playlist-first");
const second = document.getElementById("playlist-second");
const run = document.getElementById("playlist-run");
const status = document.getElementById("playlist-status");
const results = document.getElementById("playlist-results");
const maxBytes = 1024 * 1024;
const decoder = new TextDecoder();

function add(parent, tag, value) {
    const node = document.createElement(tag);
    if (value !== undefined) node.textContent = value;
    parent.append(node);
    return node;
}

function showReport(title, report) {
    const section = add(results, "section");
    add(section, "h2", title);
    add(section, "p", `${report.channels} channels · ${report.aliases} P25 talkgroup aliases · ${report.error_count} issues`);
    if (!report.error_count) return;
    const list = add(section, "ul");
    for (const error of report.errors) add(list, "li", error);
    if (report.error_count > report.errors.length) {
        add(section, "p", `Showing the first ${report.errors.length} issues.`);
    }
}

function showChanges(changes) {
    add(results, "h2", "P25 talkgroup alias changes");
    add(results, "p", `${changes.added} added · ${changes.removed} removed · ${changes.renamed} renamed`);
    if (!changes.rows.length) return;
    const region = add(results, "div");
    region.className = "scroll";
    region.tabIndex = 0;
    region.setAttribute("role", "region");
    region.setAttribute("aria-label", "Alias changes");
    const table = add(region, "table");
    const head = add(add(table, "thead"), "tr");
    for (const title of ["Change", "Alias list", "Talkgroup ID", "Previous name", "New name"]) {
        add(head, "th", title).scope = "col";
    }
    const body = add(table, "tbody");
    for (const change of changes.rows) {
        const row = add(body, "tr");
        for (const value of [change.change, change.list, change.talkgroup, change.old_name, change.new_name]) {
            add(row, "td", value ?? "—");
        }
    }
    if (changes.added + changes.removed + changes.renamed > changes.rows.length) {
        add(results, "p", `Showing the first ${changes.rows.length} changes.`);
    }
}

async function start() {
    const asset = await fetch("/assets/playlist-check.wasm");
    if (!asset.ok) throw new Error("Checker unavailable");
    const {instance} = await WebAssembly.instantiateStreaming(asset);
    const {memory, reserve_input, inspect, result_pointer} = instance.exports;
    first.disabled = second.disabled = run.disabled = false;
    status.textContent = "Ready to check files.";

    run.addEventListener("click", async () => {
        results.replaceChildren();
        const files = [first.files[0], second.files[0]];
        if (!files[0]) {
            status.textContent = "Choose a playlist XML file.";
            first.focus();
            return;
        }
        if (files.some(file => file && (file.size === 0 || file.size > maxBytes))) {
            status.textContent = "Choose XML files between 1 byte and 1 MiB.";
            return;
        }
        first.disabled = second.disabled = run.disabled = true;
        status.textContent = "Checking playlists…";
        try {
            for (const [index, file] of files.entries()) {
                if (!file) continue;
                const bytes = new Uint8Array(await file.arrayBuffer());
                const pointer = reserve_input(index, bytes.length);
                if (!pointer) throw new Error("Input unavailable");
                new Uint8Array(memory.buffer, pointer, bytes.length).set(bytes);
            }
            const length = inspect(Boolean(files[1]));
            const report = JSON.parse(decoder.decode(new Uint8Array(memory.buffer, result_pointer(), length)));
            if (report.error) {
                status.textContent = report.error;
            } else {
                showReport(files[1] ? "Original playlist" : "Playlist check", report.first);
                if (report.second) showReport("Newer playlist", report.second);
                if (report.changes) showChanges(report.changes);
                status.textContent = report.first.error_count || report.second?.error_count
                    ? "Review the reported issues. Comparison requires two playlists that pass the checks."
                    : "Checks complete.";
            }
        } catch {
            status.textContent = "The checker could not read those files.";
        } finally {
            first.disabled = second.disabled = run.disabled = false;
        }
    });
}

start().catch(() => {
    status.textContent = "The local checker could not start. Reload the page in a browser with WebAssembly enabled.";
});
