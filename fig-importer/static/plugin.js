// Penpot plugin entrypoint executed inside Penpot's SES plugin sandbox.
penpot.ui.open("Figma Importer", `?theme=${penpot.theme}`, {
  width: 460,
  height: 660,
});

// Keep the embedded importer UI synchronized when the user switches Penpot's theme.
penpot.on("themechange", (theme) => {
  penpot.ui.sendMessage({
    source: "penpot",
    type: "themechange",
    theme,
  });
});

// Send initial workspace context if available so the UI can prefill defaults.
try {
  penpot.ui.sendMessage({
    source: "penpot",
    type: "init",
    theme: penpot.theme,
    currentFileName: penpot.currentFile?.name ?? null,
  });
} catch {
  // Ignore when invoked without active file context.
}
