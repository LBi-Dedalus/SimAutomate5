// Settings dialog, opened from the sidebar footer. Each action resolves to the message to show,
// or null when the user cancelled; a rejection is shown as an error.
import { exportTemplates, importTemplates } from "../templates/templates.js";
import { bindHint } from "../tooltip.js";
import { logError } from "../log.js";

const $ = (id) => document.getElementById(id);

let busy = false;

const templateCount = (n) => `${n} template${n === 1 ? "" : "s"}`;

function showResult(text, kind = "ok") {
  const node = $("settings-result");
  node.textContent = text ?? "";
  node.className = text ? kind : "hidden";
}

function open() {
  const dialog = $("settings-dialog");
  if (dialog.open) return;
  if (!busy) showResult(null);
  dialog.showModal();
}

/** Runs one action at a time and shows its outcome in the dialog. */
async function run(name, action) {
  if (busy) return;
  busy = true;
  showResult(null);
  try {
    showResult(await action());
  } catch (err) {
    showResult(`${name} failed: ${err?.message ?? err}`, "error");
    // The reason is not logged: it can quote the content of the file.
    logError(`${name} failed`, "settings.js");
  } finally {
    busy = false;
  }
}

async function runExport() {
  const result = await exportTemplates();
  if (!result) return null;
  const note = result.unsavedDraft ? "\nUnsaved changes in the template editor are not included." : "";
  return `Exported ${templateCount(result.count)} to ${result.path}${note}`;
}

async function runImport() {
  const result = await importTemplates();
  if (!result) return null;
  const note = result.keptDraft
    ? `\nYour unsaved changes to “${result.keptDraft}” were kept: saving them replaces the imported version, discarding them shows it.`
    : "";
  return `Imported ${templateCount(result.added + result.replaced)}: ${result.added} added, ${result.replaced} overwritten.${note}`;
}

window.actions ??= {};
window.actions.settings = {
  open,
  exportTemplates: () => run("Export", runExport),
  importTemplates: () => run("Import", runImport),
};

bindHint($("settings-open"), { key: "hint:settings", text: "Settings", prefer: "top" });
