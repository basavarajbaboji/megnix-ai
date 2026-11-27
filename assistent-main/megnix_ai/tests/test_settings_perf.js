import assert from 'node:assert';
import fs from 'node:fs';
import path from 'node:path';

const stylesPath = path.resolve('src/styles.css');
const stylesContent = fs.readFileSync(stylesPath, 'utf8');

// 1. Verify CSS GPU layer promotion and containment in styles.css
assert(
  stylesContent.includes('.settings-panel {') &&
  stylesContent.includes('transform: translateZ(0);') &&
  stylesContent.includes('will-change: transform;'),
  'settings-panel must have GPU compositor promotion'
);

assert(
  stylesContent.includes('.settings-menu {') &&
  stylesContent.includes('will-change: scroll-position;'),
  'settings-menu must have dedicated GPU scrolling layer'
);

assert(
  stylesContent.includes('.submenu-content {') &&
  stylesContent.includes('transform: translateZ(0);') &&
  stylesContent.includes('will-change: scroll-position;'),
  'submenu-content must have dedicated GPU scrolling layer'
);

assert(
  stylesContent.includes('.note-item {') &&
  stylesContent.includes('content-visibility: auto;'),
  'note-item must have content-visibility optimization'
);

assert(
  stylesContent.includes('.healing-event {') &&
  stylesContent.includes('content-visibility: auto;'),
  'healing-event must have content-visibility optimization'
);

// 1b. Verify dropdown stacking context fix
assert(
  !stylesContent.match(/\.submenu-group\s*\{[^}]*contain\s*:[^}]*layout/s),
  '.submenu-group must not isolate layout/stacking context which overlaps dropdowns'
);
assert(
  stylesContent.includes('.submenu-group.has-open-select') &&
  stylesContent.includes('.custom-select-wrapper.open {'),
  'styles.css must elevate open select wrappers and parent submenu-group'
);

const mainPath = path.resolve('src/main.js');
const mainContent = fs.readFileSync(mainPath, 'utf8');
assert(
  mainContent.includes('closeAllCustomSelects'),
  'main.js must define closeAllCustomSelects helper for clean dropdown lifecycle'
);


// 2. Verify diagnostics.js has caching
const diagPath = path.resolve('src/modules/diagnostics.js');
const diagContent = fs.readFileSync(diagPath, 'utf8');
assert(diagContent.includes('DIAG_CACHE_TTL'), 'diagnostics.js must define DIAG_CACHE_TTL');
assert(diagContent.includes('healthCache'), 'diagnostics.js must use in-memory healthCache');
assert(diagContent.includes('healingLogsCache'), 'diagnostics.js must use in-memory healingLogsCache');
assert(diagContent.includes('graphStatsCache'), 'diagnostics.js must use in-memory graphStatsCache');

// 3. Verify permissions.js has caching
const permPath = path.resolve('src/modules/permissions.js');
const permContent = fs.readFileSync(permPath, 'utf8');
assert(permContent.includes('securityModeCache'), 'permissions.js must use securityModeCache');
assert(permContent.includes('licenseStatusCache'), 'permissions.js must use licenseStatusCache');

// 4. Verify mesh_sync.js has caching
const meshPath = path.resolve('src/modules/mesh_sync.js');
const meshContent = fs.readFileSync(meshPath, 'utf8');
assert(meshContent.includes('orgDetailsCache'), 'mesh_sync.js must use orgDetailsCache');
assert(meshContent.includes('meshNodesCache'), 'mesh_sync.js must use meshNodesCache');

// 5. Verify memory_manager.js has caching
const memPath = path.resolve('src/modules/memory_manager.js');
const memContent = fs.readFileSync(memPath, 'utf8');
assert(memContent.includes('personalContextCache'), 'memory_manager.js must use personalContextCache');
assert(memContent.includes('systemNotesCache'), 'memory_manager.js must use systemNotesCache');

console.log('✅ All settings performance, GPU layer promotion, and caching tests passed successfully!');
