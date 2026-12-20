// Accessible entity list for the hypergraph renderer.
//
// Virtualized listbox: the sizer carries the full list height while only
// the rows near the scroll viewport exist in the DOM. Rebuilding the
// visible-entity list then costs milliseconds instead of a 1000-row
// layout/paint that blocks the render loop and trips the long-task gate.
//
// Click or Enter focuses an entity in the graph; arrow keys move selection
// and scroll the selection into view.

const STYLE_ID = "kogwistar-entity-list-style";
const ROW_HEIGHT = 26;
const VIEWPORT_HEIGHT = 400;
const VISIBLE_ROWS = Math.ceil(VIEWPORT_HEIGHT / ROW_HEIGHT);
const BUFFER_ROWS = 5;
const LIST_TOP = 80;
const LIST_LEFT = 10;
const LIST_WIDTH = 260;

const STYLE = `
.entity-list { position: absolute; top: ${LIST_TOP}px; left: ${LIST_LEFT}px; width: ${LIST_WIDTH}px; height: ${VIEWPORT_HEIGHT}px; overflow-y: auto; background: white; border: 1px solid #d9deea; border-radius: 0.5rem; box-shadow: 0 4px 12px rgba(23, 32, 51, 0.15); z-index: 10; font: 12px/1.4 system-ui, sans-serif; }
.entity-sizer { position: relative; width: 100%; pointer-events: none; }
.entity-item { position: absolute; left: 0; width: 100%; height: ${ROW_HEIGHT}px; box-sizing: border-box; display: flex; align-items: center; gap: 0.5rem; padding: 0 0.6rem; border: none; background: transparent; color: #172033; cursor: pointer; text-align: left; border-radius: 0.35rem; font-size: 11px; }
.entity-item.selected { background: #eef2ff; }
.entity-item:not(.selected) { pointer-events: none; }
.entity-dot { display: inline-block; width: 8px; height: 8px; border-radius: 50%; flex-shrink: 0; }
.entity-label { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.entity-count { font-size: 10px; color: #5b6474; margin-left: auto; }
.entity-note { position: absolute; top: ${LIST_TOP + VIEWPORT_HEIGHT + 6}px; left: ${LIST_LEFT}px; width: ${LIST_WIDTH}px; box-sizing: border-box; font: 11px/1.4 system-ui, sans-serif; color: #5b6474; z-index: 10; }
`;

function ensureStyle() {
  if (document.getElementById(STYLE_ID)) return;
  const style = document.createElement("style");
  style.id = STYLE_ID;
  style.textContent = STYLE;
  document.head.appendChild(style);
}

export function createEntityList({ container, navigator, onFocus }) {
  ensureStyle();
  const list = document.createElement("div");
  list.setAttribute("role", "listbox");
  list.setAttribute("aria-label", "Entities");
  list.tabIndex = 0;
  list.className = "entity-list";
  const sizer = document.createElement("div");
  sizer.className = "entity-sizer";
  list.appendChild(sizer);
  container.appendChild(list);

  const note = document.createElement("div");
  note.className = "entity-note";
  container.appendChild(note);

  let entities = [];
  let selectedIndex = -1;
  let focusMode = "all"; // all | node | hyperedge | binary-edge | cluster
  let items = new Map(); // rendered index -> option button
  let scrollQueued = false;

  const filteredEntities = () => entities.filter((entity) => (
    focusMode === "all" || entity.kind === focusMode
  ));

  const buildItem = (entity, index, total) => {
    const item = document.createElement("button");
    item.type = "button";
    item.className = "entity-item";
    item.setAttribute("role", "option");
    item.setAttribute("aria-setsize", String(total));
    item.setAttribute("aria-posinset", String(index + 1));
    item.setAttribute("aria-selected", index === selectedIndex ? "true" : "false");
    item.tabIndex = index === selectedIndex ? 0 : -1;
    item.title = `${entity.kind}: ${entity.id}`;
    item.style.top = `${index * ROW_HEIGHT}px`;
    if (index === selectedIndex) item.classList.add("selected");

    const dot = document.createElement("span");
    dot.className = "entity-dot";
    dot.style.background = entity.color;

    const label = document.createElement("span");
    label.className = "entity-label";
    label.textContent = entity.id;

    const count = document.createElement("span");
    count.className = "entity-count";
    count.textContent = entity.clusterSize > 1 ? ` (+${entity.clusterSize - 1})` : "";

    item.append(dot, label, count);
    item.addEventListener("click", () => {
      selectedIndex = index;
      applySelectionStyles();
      onFocus?.(entity.id, entity.kind);
      navigator?.focusEntity?.(entity.id);
    });
    item.addEventListener("mouseenter", () => {
      if (selectedIndex === index) return;
      selectedIndex = index;
      applySelectionStyles();
    });
    return item;
  };

  const applySelectionStyles = () => {
    for (const [index, item] of items) {
      const selected = index === selectedIndex;
      item.classList.toggle("selected", selected);
      item.setAttribute("aria-selected", selected ? "true" : "false");
      item.tabIndex = selected ? 0 : -1;
    }
  };

  const renderSlice = () => {
    const filtered = filteredEntities();
    const total = filtered.length;
    sizer.style.height = `${total * ROW_HEIGHT}px`;
    const first = Math.max(0, Math.floor(list.scrollTop / ROW_HEIGHT) - BUFFER_ROWS);
    const last = Math.min(total, first + VISIBLE_ROWS + BUFFER_ROWS * 2);
    for (const [index, item] of items) {
      if (index < first || index >= last) {
        item.remove();
        items.delete(index);
      }
    }
    for (let index = first; index < last; index += 1) {
      if (items.has(index)) continue;
      const item = buildItem(filtered[index], index, total);
      sizer.appendChild(item);
      items.set(index, item);
    }
    note.textContent = total > 0 ? `${total} entities` : "no entities";
  };

  const resetList = () => {
    sizer.textContent = "";
    items.clear();
    renderSlice();
  };

  const ensureVisible = (index) => {
    const top = index * ROW_HEIGHT;
    const bottom = top + ROW_HEIGHT;
    if (top < list.scrollTop) list.scrollTop = top;
    else if (bottom > list.scrollTop + VIEWPORT_HEIGHT) list.scrollTop = bottom - VIEWPORT_HEIGHT;
  };

  const setEntities = (newEntities, mode = "all") => {
    entities = newEntities;
    focusMode = mode;
    const total = filteredEntities().length;
    if (total === 0) selectedIndex = -1;
    else if (selectedIndex >= total) selectedIndex = total - 1;
    else if (selectedIndex < 0) selectedIndex = 0;
    resetList();
  };

  const selectNext = (delta) => {
    const total = filteredEntities().length;
    if (total === 0) return;
    selectedIndex = selectedIndex < 0 ? 0 : (selectedIndex + delta + total) % total;
    ensureVisible(selectedIndex);
    renderSlice();
    items.get(selectedIndex)?.focus({ preventScroll: true });
  };

  const focusSelected = () => {
    const entity = filteredEntities()[selectedIndex];
    if (!entity) return;
    onFocus?.(entity.id, entity.kind);
    navigator?.focusEntity?.(entity.id);
  };

  const setFilter = (mode) => {
    focusMode = mode;
    selectedIndex = filteredEntities().length > 0 ? 0 : -1;
    resetList();
  };

  list.addEventListener("scroll", () => {
    if (scrollQueued) return;
    scrollQueued = true;
    requestAnimationFrame(() => {
      scrollQueued = false;
      renderSlice();
    });
  }, { passive: true });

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
      applySelectionStyles();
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
