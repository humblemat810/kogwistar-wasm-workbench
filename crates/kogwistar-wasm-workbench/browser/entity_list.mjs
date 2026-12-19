// Accessible entity list for the hypergraph renderer.
//
// Scrollable list of visible entities with keyboard navigation.
// Click or Enter to focus an entity in the graph.

export function createEntityList({ container, navigator, onFocus }) {
  const list = document.createElement("div");
  list.role = "listbox";
  list.tabIndex = 0;
  list.className = "entity-list";
  list.style.cssText = `
    position: absolute;
    top: 80px;
    left: 10px;
    width: 260px;
    max-height: 400px;
    overflow-y: auto;
    background: white;
    border: 1px solid #d9deea;
    border-radius: 0.5rem;
    box-shadow: 0 4px 12px rgba(23, 32, 51, 0.15);
    padding: 0.5rem;
    z-index: 10;
    font: 12px/1.4 system-ui, sans-serif;
  `;
  container.appendChild(list);

  let entities = [];
  let selectedIndex = -1;
  let focusMode = "all"; // all | node | hyperedge | binary-edge

  const render = () => {
    list.innerHTML = "";
    const filtered = entities.filter((e) => {
      if (focusMode === "all") return true;
      return e.kind === focusMode;
    });

    filtered.forEach((entity, index) => {
      const item = document.createElement("button");
      item.type = "button";
      item.role = "option";
      item.ariaSelected = index === selectedIndex ? "true" : "false";
      item.tabIndex = index === selectedIndex ? 0 : -1;
      item.className = `entity-item ${index === selectedIndex ? "selected" : ""}`;
      item.style.cssText = `
        display: flex;
        align-items: center;
        gap: 0.5rem;
        padding: 0.45rem 0.6rem;
        border: none;
        background: ${index === selectedIndex ? "#eef2ff" : "transparent"};
        color: #172033;
        cursor: pointer;
        width: 100%;
        text-align: left;
        border-radius: 0.35rem;
        font-size: 11px;
      `;
      item.title = `${entity.kind}: ${entity.id}`;

      const dot = document.createElement("span");
      dot.style.cssText = `
        display: inline-block;
        width: 8px;
        height: 8px;
        border-radius: 50%;
        background: ${entity.color};
        flex-shrink: 0;
      `;

      const label = document.createElement("span");
      label.textContent = entity.id;
      label.style.cssText = "overflow: hidden; text-overflow: ellipsis; white-space: nowrap;";

      const count = entity.clusterSize > 1
        ? ` (+${entity.clusterSize - 1})`
        : "";
      const countSpan = document.createElement("span");
      countSpan.textContent = count;
      countSpan.style.cssText = "font-size: 10px; color: #5b6474; margin-left: auto;";

      item.appendChild(dot);
      item.appendChild(label);
      item.appendChild(countSpan);

      item.addEventListener("click", () => {
        selectedIndex = index;
        onFocus?.(entity.id, entity.kind);
        navigator?.focusEntity?.(entity.id);
        render();
      });

      item.addEventListener("mouseenter", () => {
        selectedIndex = index;
        render();
      });

      list.appendChild(item);
    });
  };

  const setEntities = (newEntities, mode = "all") => {
    entities = newEntities;
    focusMode = mode;
    selectedIndex = entities.length > 0 ? 0 : -1;
    render();
  };

  const selectNext = (delta) => {
    const filtered = entities.filter((e) => {
      if (focusMode === "all") return true;
      return e.kind === focusMode;
    });
    if (filtered.length === 0) return;
    selectedIndex = (selectedIndex + delta + filtered.length) % filtered.length;
    render();
    const item = list.querySelector(`[role="option"]`);
    if (item) item.focus();
  };

  const focusSelected = () => {
    const filtered = entities.filter((e) => {
      if (focusMode === "all") return true;
      return e.kind === focusMode;
    });
    if (selectedIndex >= 0 && selectedIndex < filtered.length) {
      const entity = filtered[selectedIndex];
      onFocus?.(entity.id, entity.kind);
      navigator?.focusEntity?.(entity.id);
    }
  };

  const setFilter = (mode) => {
    focusMode = mode;
    selectedIndex = entities.length > 0 ? 0 : -1;
    render();
  };

  // Keyboard navigation
  list.addEventListener("keydown", (event) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      selectNext(1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      selectNext(-1);
    } else if (event.key === "Enter") {
      event.preventDefault();
      focusSelected();
    } else if (event.key === "Escape") {
      selectedIndex = -1;
      render();
    }
  });

  return {
    setEntities,
    selectNext,
    focusSelected,
    setFilter,
    element: list,
  };
}

