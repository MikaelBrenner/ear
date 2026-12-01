#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const ROOT = process.cwd();
const ROADMAP_PATH = path.join(ROOT, "tracker", "ROADMAP.json");
const STATE_PATH = path.join(ROOT, "tracker", "STATE.md");

const VALID_WAVE_STATUSES = new Set(["pending", "in_progress", "blocked", "done"]);
const VALID_TASK_STATUSES = new Set(["pending", "in_progress", "blocked", "done", "skipped"]);

function fail(msg) {
  console.error(`[tracker:check] ERROR: ${msg}`);
  process.exitCode = 1;
}

if (!fs.existsSync(ROADMAP_PATH)) {
  fail(`Missing ${ROADMAP_PATH}`);
  process.exit(1);
}
if (!fs.existsSync(STATE_PATH)) {
  fail(`Missing ${STATE_PATH}`);
  process.exit(1);
}

let roadmap;
try {
  roadmap = JSON.parse(fs.readFileSync(ROADMAP_PATH, "utf8"));
} catch (err) {
  fail(`Invalid JSON in tracker/ROADMAP.json: ${err.message}`);
  process.exit(1);
}

if (!Array.isArray(roadmap.waves) || roadmap.waves.length === 0) {
  fail("ROADMAP.json must contain a non-empty 'waves' array.");
  process.exit(1);
}

const waveIds = new Set();
const waveById = new Map();
const taskIds = new Set();
let activeCount = 0;

for (const wave of roadmap.waves) {
  if (!wave.id || !wave.name) {
    fail(`Wave missing id or name: ${JSON.stringify(wave)}`);
    continue;
  }
  if (waveIds.has(wave.id)) {
    fail(`Duplicate wave id: ${wave.id}`);
  }
  waveIds.add(wave.id);
  waveById.set(wave.id, wave);

  if (!VALID_WAVE_STATUSES.has(wave.status)) {
    fail(`Wave ${wave.id} has invalid status '${wave.status}'`);
  }
  if (wave.status === "in_progress") {
    activeCount += 1;
  }

  if (!Array.isArray(wave.tasks) || wave.tasks.length === 0) {
    fail(`Wave ${wave.id} must have at least one task.`);
    continue;
  }

  let allTasksTerminal = true;
  let anyTaskActive = false;

  for (const task of wave.tasks) {
    if (!task.id || !task.title) {
      fail(`Task in wave ${wave.id} missing id or title`);
      continue;
    }
    if (taskIds.has(task.id)) {
      fail(`Duplicate task id: ${task.id}`);
    }
    taskIds.add(task.id);

    if (!VALID_TASK_STATUSES.has(task.status)) {
      fail(`Task ${task.id} has invalid status '${task.status}'`);
    }
    if (!Array.isArray(task.acceptanceCriteria) || task.acceptanceCriteria.length === 0) {
      fail(`Task ${task.id} must define non-empty acceptanceCriteria`);
    }
    if (task.status !== "done" && task.status !== "skipped") {
      allTasksTerminal = false;
    }
    if (task.status === "in_progress") {
      anyTaskActive = true;
    }
  }

  if (wave.status === "done" && !allTasksTerminal) {
    fail(`Wave ${wave.id} is marked 'done' but still has incomplete tasks.`);
  }
  if (wave.status === "pending" && anyTaskActive) {
    fail(`Wave ${wave.id} is marked 'pending' but has an 'in_progress' task.`);
  }
}

// Validate dependency DAG and ordering
for (const wave of roadmap.waves) {
  for (const depId of wave.dependsOn ?? []) {
    if (!waveById.has(depId)) {
      fail(`Wave ${wave.id} depends on unknown wave '${depId}'`);
      continue;
    }
    const dep = waveById.get(depId);
    if ((wave.status === "in_progress" || wave.status === "done") && dep.status !== "done") {
      fail(`Wave ${wave.id} is '${wave.status}' but dependency '${depId}' is '${dep.status}'`);
    }
  }
}

if (activeCount > 1) {
  fail(`At most one wave should be 'in_progress' at a time (found ${activeCount}).`);
}

if (roadmap.activeWaveId !== null && !waveById.has(roadmap.activeWaveId)) {
  fail(`activeWaveId '${roadmap.activeWaveId}' does not exist in waves.`);
}
if (roadmap.nextWaveId !== null && !waveById.has(roadmap.nextWaveId)) {
  fail(`nextWaveId '${roadmap.nextWaveId}' does not exist in waves.`);
}

if (process.exitCode && process.exitCode !== 0) {
  process.exit(process.exitCode);
}

// Print crisp summary
const doneWaves = roadmap.waves.filter((w) => w.status === "done").length;
const totalTasks = taskIds.size;
const doneTasks = roadmap.waves
  .flatMap((w) => w.tasks)
  .filter((t) => t.status === "done" || t.status === "skipped").length;

console.log(
  `[tracker:check] OK — ${roadmap.project} ${roadmap.targetVersion} | Waves: ${doneWaves}/${roadmap.waves.length} done | Tasks: ${doneTasks}/${totalTasks} done | Active: ${roadmap.activeWaveId ?? "none"} | Next: ${roadmap.nextWaveId ?? "none"}`
);
