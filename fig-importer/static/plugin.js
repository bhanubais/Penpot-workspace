// Penpot plugin entrypoint executed inside Penpot's SES plugin sandbox.
penpot.ui.open("Figma Importer", `?theme=${penpot.theme}`, {
  width: 440,
  height: 620,
});

// Keep the embedded importer UI synchronized when the user switches Penpot's theme.
penpot.on("themechange", (theme) => {
  penpot.ui.sendMessage({
    source: "penpot",
    type: "themechange",
    theme,
  });
});

// Send initial workspace context if available so the UI can synchronize theme immediately.
try {
  penpot.ui.sendMessage({
    source: "penpot",
    type: "init",
    theme: penpot.theme,
    currentFileName: penpot.currentFile?.name ?? null,
  });
} catch {
  // Ignore when invoked outside an active file context.
}
