import { describe, expect, it } from "vitest";

import { reduceJob, type Job } from "./jobs";

const base: Job = {
  id: "j",
  toolId: "rotate",
  files: ["a.pdf", "b.pdf"],
  tasks: [{ status: "queued" }, { status: "queued" }],
  finished: false,
  cancelled: false,
};

describe("reduceJob", () => {
  it("isole les erreurs par fichier", () => {
    let job = reduceJob(base, { type: "task_started", job: "j", task: 0 });
    job = reduceJob(job, { type: "task_progress", job: "j", task: 0, done: 2, total: 3 });
    expect(job.tasks[0]).toEqual({ status: "running", done: 2, total: 3 });

    job = reduceJob(job, {
      type: "task_failed",
      job: "j",
      task: 1,
      error: { code: "malformed_pdf", message: "x" },
    });
    job = reduceJob(job, {
      type: "task_succeeded",
      job: "j",
      task: 0,
      outputs: ["a_pivote.pdf"],
      warnings: [],
      reports: [],
    });
    expect(job.tasks.map((t) => t.status)).toEqual(["succeeded", "failed"]);

    job = reduceJob(job, {
      type: "job_finished",
      job: "j",
      succeeded: 1,
      failed: 1,
      cancelled: false,
      elapsed_ms: 12,
    });
    expect(job.finished).toBe(true);
  });

  it("ne modifie pas l'objet d'origine", () => {
    reduceJob(base, { type: "task_started", job: "j", task: 0 });
    expect(base.tasks[0]).toEqual({ status: "queued" });
  });
});
