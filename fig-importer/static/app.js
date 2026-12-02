(() => {
  const STORAGE_PROJECT_KEY = "fig-importer:last-project-id";

  const form = document.getElementById("import-form");
  const dropzone = document.getElementById("dropzone");
  const dropzoneEmpty = document.getElementById("dropzone-empty");
  const dropzoneSelected = document.getElementById("dropzone-selected");
  const fileInput = document.getElementById("fig-file");
  const chooseFileBtn = document.getElementById("choose-file-btn");
  const replaceFileBtn = document.getElementById("replace-file-btn");
  const selectedFileNameEl = document.getElementById("selected-file-name");
  const selectedFileSizeEl = document.getElementById("selected-file-size");
  const clearFileBtn = document.getElementById("clear-file-btn");
  const fileErrorEl = document.getElementById("file-error");

  const projectSelect = document.getElementById("project-id");
  const projectErrorEl = document.getElementById("project-error");
  const fileNameInput = document.getElementById("file-name");
  const keepTokensInput = document.getElementById("keep-tokens");
  const importBtn = document.getElementById("import-btn");
  const checkBtn = document.getElementById("check-btn");
  const refreshProjectsBtn = document.getElementById("refresh-projects-btn");
  const retryAuthBtn = document.getElementById("retry-auth-btn");
  const authBanner = document.getElementById("auth-banner");
  const sessionBadge = document.getElementById("session-badge");
  const sessionBadgeText = document.getElementById("session-badge-text");

  const progressPanel = document.getElementById("progress-panel");
  const stageLabel = document.getElementById("stage-label");
  const stageStep = document.getElementById("stage-step");
  const progressBar = document.getElementById("import-progress");
  const stageItems = Array.from(document.querySelectorAll(".stages li"));
  const liveStatus = document.getElementById("live-status");
  const errorAlert = document.getElementById("error-alert");

  const resultCard = document.getElementById("result-card");
  const resultBadge = document.getElementById("result-badge");
  const resultBadgeText = document.getElementById("result-badge-text");
  const resultTitle = document.getElementById("result-title");
  const resultMeta = document.getElementById("result-meta");
  const openFileLink = document.getElementById("open-file-link");
  const reportDetails = document.getElementById("report-details");
  const reportSummary = document.getElementById("report-summary");
  const reportList = document.getElementById("report-list");

  const projectFilesSection = document.getElementById("project-files-section");
  const projectFilesSummary = document.getElementById("project-files-summary");
  const projectFilesList = document.getElementById("project-files-list");

  let droppedFile = null;
  let autoFilledName = "";
  let busy = false;
  let stageTimer = null;

  function applyTheme(theme) {
    let resolved = null;
    if (theme === "dark" || theme === "default") {
      resolved = "dark";
    } else if (theme === "light") {
      resolved = "light";
    }
    if (!resolved) return;

    const root = document.documentElement;
    if (root.getAttribute("data-theme") === resolved) return;

    // Suppress transitions for one frame so surfaces switch theme in lockstep.
    root.setAttribute("data-theme-switching", "");
    root.setAttribute("data-theme", resolved);
    requestAnimationFrame(() => root.removeAttribute("data-theme-switching"));
  }

  // Apply initial ?theme= from Penpot plugin iframe search or hash query parameters.
  const searchTheme = new URLSearchParams(window.location.search).get("theme");
  const hashQuery = window.location.hash.includes("?") ? window.location.hash.split("?")[1] : "";
  applyTheme(searchTheme || new URLSearchParams(hashQuery).get("theme"));

  window.addEventListener("message", (event) => {
    const msg = event.data;
    if (msg && typeof msg === "object" && msg.source === "penpot" && (msg.type === "themechange" || msg.type === "init")) {
      applyTheme(msg.theme);
    }
  });

  function formatBytes(bytes) {
    if (!Number.isFinite(bytes) || bytes <= 0) return "0 KB";
    if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }

  function stripFigExtension(name) {
    return name.replace(/\.(fig|penpot)$/i, "").trim();
  }

  function getSelectedFile() {
    if (droppedFile) return droppedFile;
    return fileInput.files && fileInput.files[0] ? fileInput.files[0] : null;
  }

  function setFieldError(inputEl, errorEl, message, wrapperEl) {
    if (message) {
      inputEl.setAttribute("aria-invalid", "true");
      if (wrapperEl) wrapperEl.setAttribute("data-invalid", "true");
      errorEl.textContent = message;
      errorEl.hidden = false;
    } else {
      inputEl.removeAttribute("aria-invalid");
      if (wrapperEl) wrapperEl.removeAttribute("data-invalid");
      errorEl.textContent = "";
      errorEl.hidden = true;
    }
  }

  function selectFile(file) {
    droppedFile = file || null;
    if (!file) {
      fileInput.value = "";
      dropzoneEmpty.hidden = false;
      dropzoneSelected.hidden = true;
      selectedFileNameEl.textContent = "";
      selectedFileNameEl.removeAttribute("title");
      selectedFileSizeEl.textContent = "";
      if (fileNameInput.value.trim() === autoFilledName) {
        fileNameInput.value = "";
        autoFilledName = "";
      }
      return;
    }

    selectedFileNameEl.textContent = file.name;
    selectedFileNameEl.title = file.name;
    selectedFileSizeEl.textContent = formatBytes(file.size);
    dropzoneEmpty.hidden = true;
    dropzoneSelected.hidden = false;
    setFieldError(chooseFileBtn, fileErrorEl, "", dropzone);

    const current = fileNameInput.value.trim();
    if (!current || current === autoFilledName) {
      const derived = stripFigExtension(file.name);
      fileNameInput.value = derived;
      autoFilledName = derived;
    }
  }

  fileInput.addEventListener("change", () => {
    const chosen = fileInput.files && fileInput.files[0] ? fileInput.files[0] : null;
    if (chosen) {
      selectFile(chosen);
    }
  });

  function openFilePicker() {
    if (busy) return;
    fileInput.click();
  }

  chooseFileBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    openFilePicker();
  });

  replaceFileBtn.addEventListener("click", openFilePicker);

  dropzoneEmpty.addEventListener("click", openFilePicker);

  clearFileBtn.addEventListener("click", () => {
    selectFile(null);
    chooseFileBtn.focus();
  });

  ["dragenter", "dragover"].forEach((evtName) => {
    dropzone.addEventListener(evtName, (e) => {
      e.preventDefault();
      dropzone.classList.add("is-dragover");
    });
  });

  ["dragleave", "drop"].forEach((evtName) => {
    dropzone.addEventListener(evtName, (e) => {
      e.preventDefault();
      dropzone.classList.remove("is-dragover");
    });
  });

  dropzone.addEventListener("drop", (e) => {
    const files = e.dataTransfer && e.dataTransfer.files;
    if (!files || files.length === 0) return;
    selectFile(files[0]);
  });

  projectSelect.addEventListener("change", () => {
    setFieldError(projectSelect, projectErrorEl, "");
    try {
      if (projectSelect.value) {
        localStorage.setItem(STORAGE_PROJECT_KEY, projectSelect.value);
      }
    } catch {
      // Ignore storage restrictions.
    }
    loadProjectFiles(projectSelect.value);
  });

  projectSelect.addEventListener("blur", () => {
    if (projectSelect.value) {
      setFieldError(projectSelect, projectErrorEl, "");
    }
  });

  function setSessionBadge(variant, label) {
    sessionBadge.className = `badge ${variant}`;
    sessionBadgeText.textContent = label;
  }

  async function loadProjects() {
    setSessionBadge("badge-neutral", "Checking session…");

    try {
      const res = await fetch("/fig-importer/api/projects", {
        credentials: "include",
        headers: { Accept: "application/json" },
      });

      if (res.status === 401 || res.status === 403) {
        authBanner.hidden = false;
        setSessionBadge("badge-warn", "Sign in needed");
        populateProjects([]);
        return;
      }

      const data = await res.json();
      if (!res.ok || !data.ok) {
        throw new Error(data.error || `Failed to load projects (${res.status})`);
      }

      authBanner.hidden = true;
      setSessionBadge("badge-success", "Session ready");
      populateProjects(Array.isArray(data.projects) ? data.projects : []);
    } catch (err) {
      setSessionBadge("badge-warn", "Offline");
      populateProjects([]);
      showError(err instanceof Error ? err.message : "Unable to load Penpot projects.");
    }
  }

  function populateProjects(projects) {
    projectSelect.textContent = "";

    if (projects.length === 0) {
      const opt = document.createElement("option");
      opt.value = "";
      opt.textContent = "No editable projects found";
      projectSelect.appendChild(opt);
      return;
    }

    let savedId = null;
    try {
      savedId = localStorage.getItem(STORAGE_PROJECT_KEY);
    } catch {
      savedId = null;
    }

    const byTeam = new Map();
    for (const p of projects) {
      const list = byTeam.get(p.teamName) || [];
      list.push(p);
      byTeam.set(p.teamName, list);
    }

    let preferredId = null;
    for (const [teamName, items] of byTeam.entries()) {
      const parent = byTeam.size > 1 ? document.createElement("optgroup") : projectSelect;
      if (byTeam.size > 1) {
        parent.label = teamName;
        projectSelect.appendChild(parent);
      }

      for (const proj of items) {
        const opt = document.createElement("option");
        opt.value = proj.id;
        opt.textContent = byTeam.size > 1 ? proj.name : `${proj.teamName} / ${proj.name}`;
        parent.appendChild(opt);
        if (proj.id === savedId) {
          preferredId = proj.id;
        } else if (!preferredId && proj.isDefault) {
          preferredId = proj.id;
        }
      }
    }

    projectSelect.value = preferredId || projects[0].id;
    setFieldError(projectSelect, projectErrorEl, "");
    loadProjectFiles(projectSelect.value);
  }

  async function loadProjectFiles(projectId) {
    if (!projectId) {
      projectFilesSection.hidden = true;
      projectFilesList.textContent = "";
      return;
    }

    try {
      const res = await fetch(`/fig-importer/api/files?projectId=${encodeURIComponent(projectId)}`, {
        credentials: "include",
        headers: { Accept: "application/json" },
      });
      if (!res.ok) return;
      const data = await res.json();
      if (!data.ok || !Array.isArray(data.files)) return;

      projectFilesSection.hidden = false;
      projectFilesSummary.textContent = `Files in project (${data.files.length})`;
      projectFilesList.textContent = "";

      if (data.files.length === 0) {
        const empty = document.createElement("li");
        empty.className = "hint";
        empty.textContent = "No files in this project yet. Imported .fig files will appear here.";
        projectFilesList.appendChild(empty);
        return;
      }

      const dateFmt = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
      for (const f of data.files) {
        const li = document.createElement("li");
        li.className = "files-row";

        const meta = document.createElement("div");
        meta.className = "files-row-meta";

        const nameEl = document.createElement("span");
        nameEl.className = "files-row-name";
        nameEl.textContent = f.name || "Untitled";
        meta.appendChild(nameEl);

        if (f.modifiedAt) {
          const parsed = new Date(f.modifiedAt);
          if (!Number.isNaN(parsed.valueOf())) {
            const dateEl = document.createElement("span");
            dateEl.className = "files-row-date";
            dateEl.textContent = `Updated ${dateFmt.format(parsed)}`;
            meta.appendChild(dateEl);
          }
        }

        const openLink = document.createElement("a");
        openLink.className = "btn btn-secondary btn-compact";
        openLink.href = `/#/workspace/${encodeURIComponent(projectId)}/${encodeURIComponent(f.id)}`;
        openLink.target = "_blank";
        openLink.rel = "noopener noreferrer";
        openLink.textContent = "Open";

        li.appendChild(meta);
        li.appendChild(openLink);
        projectFilesList.appendChild(li);
      }
    } catch {
      // Non-critical list; keep importer usable if listing fails.
    }
  }

  function setBusy(active, mode) {
    busy = active;
    importBtn.disabled = active;
    checkBtn.disabled = active;
    refreshProjectsBtn.disabled = active;
    chooseFileBtn.disabled = active;
    replaceFileBtn.disabled = active;
    clearFileBtn.disabled = active;
    progressPanel.hidden = !active;

    if (!active) {
      clearTimeout(stageTimer);
      stageTimer = null;
      return;
    }

    errorAlert.hidden = true;
    resultCard.hidden = true;

    const totalSteps = mode === "import" ? 3 : 2;
    stageItems.forEach((li) => {
      li.hidden = mode !== "import" && li.dataset.stage === "upload";
      li.removeAttribute("data-state");
    });

    const steps =
      mode === "import"
        ? [
            { stage: "parse", label: "Uploading & decoding Figma file…", step: `Step 1 of ${totalSteps}` },
            { stage: "convert", label: "Converting layers & validating .penpot v3…", step: `Step 2 of ${totalSteps}` },
            { stage: "upload", label: "Importing archive into Penpot…", step: `Step 3 of ${totalSteps}` },
          ]
        : [
            { stage: "parse", label: "Uploading & decoding Figma file…", step: `Step 1 of ${totalSteps}` },
            { stage: "convert", label: "Checking .fig compatibility…", step: `Step 2 of ${totalSteps}` },
          ];

    function activateStage(index) {
      const activeStep = steps[index];
      if (!activeStep) return;
      stageLabel.textContent = activeStep.label;
      stageStep.textContent = activeStep.step;
      progressBar.removeAttribute("value");
      stageItems.forEach((li) => {
        const idx = steps.findIndex((s) => s.stage === li.dataset.stage);
        if (idx === -1) return;
        li.dataset.state = idx < index ? "done" : idx === index ? "active" : "pending";
      });
    }

    activateStage(0);
    stageTimer = setTimeout(() => {
      activateStage(1);
      if (steps.length > 2) {
        stageTimer = setTimeout(() => activateStage(2), 900);
      }
    }, 350);
  }

  function showError(message) {
    errorAlert.textContent = message;
    errorAlert.hidden = false;
    liveStatus.textContent = message;
  }

  function renderResult(data, mode) {
    const report = data.report || {};
    const counts = report.counts || {};
    const events = Array.isArray(report.events) ? report.events : [];
    const errors = events.filter((e) => e && e.severity === "error");
    const warnings = events.filter((e) => e && e.severity === "warning");

    resultCard.hidden = false;
    if (mode === "import" && data.fileId && data.projectId) {
      resultBadge.className = "badge badge-success";
      resultBadgeText.textContent = "Imported";
      resultTitle.textContent = stripFigExtension(data.fileName || "Imported Design");
      resultMeta.textContent = `Validation: ${report.validation || "passed"} · Target Penpot ${report.targetPenpot || ""}`;
      openFileLink.href = `/#/workspace/${encodeURIComponent(data.projectId)}/${encodeURIComponent(data.fileId)}`;
      openFileLink.hidden = false;
      liveStatus.textContent = `Imported ${resultTitle.textContent} into Penpot.`;
    } else {
      resultBadge.className = "badge badge-neutral";
      resultBadgeText.textContent = "Checked";
      resultTitle.textContent = stripFigExtension(data.fileName || "Compatibility Check");
      resultMeta.textContent = `Validation: ${report.validation || "passed"} · No Penpot file created`;
      openFileLink.hidden = true;
      liveStatus.textContent = `Checked ${resultTitle.textContent}.`;
    }

    const skippedOrFailed = (counts.skipped ?? 0) + (counts.unsupported ?? 0) + (counts.failed ?? 0);
    document.getElementById("metric-converted").textContent = String(counts.converted ?? 0);
    document.getElementById("metric-approximated").textContent = String(counts.approximated ?? 0);
    document.getElementById("metric-detected").textContent = String(counts.detected ?? 0);
    document.getElementById("metric-skipped").textContent = String(skippedOrFailed);
    document.getElementById("metric-duration").textContent = `${report.durationMs ?? 0} ms`;
    document.getElementById("metric-size").textContent = formatBytes(data.penpotBytes || 0);

    reportList.textContent = "";
    const MAX_DISPLAYED_NOTES = 80;
    const allNotes = [
      ...errors.map((entry) => ({ entry, kindClass: "report-item-error", label: "Error" })),
      ...warnings.map((entry) => ({ entry, kindClass: "report-item-warn", label: "Warning" })),
    ];

    for (const { entry, kindClass, label } of allNotes.slice(0, MAX_DISPLAYED_NOTES)) {
      const li = document.createElement("li");
      li.className = kindClass;

      const tag = document.createElement("span");
      tag.className = "report-tag";
      tag.textContent = `${label}:`;
      li.appendChild(tag);

      const desc = entry.description || entry.message || entry.code || "Notice";
      const reason = entry.reason ? ` — ${entry.reason}` : "";
      const target = entry.element && entry.element.name ? ` (${entry.element.name})` : "";
      li.appendChild(document.createTextNode(`${desc}${reason}${target}`));
      reportList.appendChild(li);
    }

    if (allNotes.length > MAX_DISPLAYED_NOTES) {
      const li = document.createElement("li");
      li.className = "hint";
      li.textContent = `…and ${allNotes.length - MAX_DISPLAYED_NOTES} more notices.`;
      reportList.appendChild(li);
    }

    const noteCount = allNotes.length;
    reportSummary.textContent =
      noteCount > 0
        ? `Warnings & errors (${noteCount})`
        : "No warnings or unsupported features";
    reportDetails.open = errors.length > 0 || (noteCount > 0 && noteCount <= 8);
    resultCard.scrollIntoView({ block: "nearest" });
  }

  async function submitAction(mode) {
    if (busy) return;

    const file = getSelectedFile();
    if (!file) {
      setFieldError(chooseFileBtn, fileErrorEl, "Choose or drop a .fig file first.", dropzone);
      chooseFileBtn.focus();
      return;
    }
    if (!/\.fig$/i.test(file.name)) {
      setFieldError(chooseFileBtn, fileErrorEl, "Only Figma local archive (.fig) files are supported.", dropzone);
      chooseFileBtn.focus();
      return;
    }

    if (mode === "import" && !projectSelect.value) {
      setFieldError(projectSelect, projectErrorEl, "Select a target Penpot project before importing.");
      projectSelect.focus();
      return;
    }

    const formData = new FormData();
    formData.append("file", file, file.name);
    formData.append("keepTokenBindings", keepTokensInput.checked ? "true" : "false");

    const customName = fileNameInput.value.trim();
    if (customName) {
      formData.append("fileName", customName);
    }
    if (mode === "import") {
      formData.append("projectId", projectSelect.value);
    }

    setBusy(true, mode);

    try {
      const endpoint = mode === "import" ? "/fig-importer/api/import" : "/fig-importer/api/convert";
      const res = await fetch(endpoint, {
        method: "POST",
        credentials: "include",
        body: formData,
      });

      const data = await res.json();
      if (!res.ok || !data.ok) {
        if (res.status === 401 || res.status === 403) {
          authBanner.hidden = false;
        }
        throw new Error(data.error || `Request failed (${res.status})`);
      }

      progressBar.value = 100;
      setBusy(false, mode);
      renderResult(data, mode);
      if (mode === "import" && data.projectId) {
        loadProjectFiles(data.projectId);
      }
    } catch (err) {
      setBusy(false, mode);
      showError(err instanceof Error ? err.message : "Conversion failed.");
    }
  }

  form.addEventListener("submit", (e) => {
    e.preventDefault();
    submitAction("import");
  });

  checkBtn.addEventListener("click", () => {
    submitAction("convert");
  });

  refreshProjectsBtn.addEventListener("click", loadProjects);
  retryAuthBtn.addEventListener("click", loadProjects);

  loadProjects();
})();
