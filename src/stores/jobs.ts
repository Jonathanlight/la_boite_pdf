import { create } from "zustand";

import type { ErrorPayload, JobEvent } from "@/lib/bridge";

export type TaskState =
  | { status: "queued" }
  | { status: "running"; done: number; total: number }
  | { status: "succeeded"; outputs: string[]; warnings: string[]; reports: Record<string, unknown>[] }
  | { status: "failed"; error: ErrorPayload };

export interface Job {
  id: string;
  toolId: string;
  files: string[];
  tasks: TaskState[];
  finished: boolean;
  cancelled: boolean;
  elapsedMs?: number;
}

interface JobsState {
  jobs: Record<string, Job>;
  order: string[];
  add: (id: string, toolId: string, files: string[], perFile: boolean) => void;
  apply: (event: JobEvent) => void;
  clearFinished: () => void;
}

function updateTask(job: Job, index: number, next: TaskState): Job {
  const tasks = job.tasks.slice();
  tasks[index] = next;
  return { ...job, tasks };
}

/** Réducteur pur, testé indépendamment de Tauri. */
export function reduceJob(job: Job, e: JobEvent): Job {
  switch (e.type) {
    case "task_started":
      return updateTask(job, e.task, { status: "running", done: 0, total: 0 });
    case "task_progress":
      return updateTask(job, e.task, { status: "running", done: e.done, total: e.total });
    case "task_succeeded":
      return updateTask(job, e.task, {
        status: "succeeded",
        outputs: e.outputs,
        warnings: e.warnings,
        reports: e.reports,
      });
    case "task_failed":
      return updateTask(job, e.task, { status: "failed", error: e.error });
    case "job_finished":
      return { ...job, finished: true, cancelled: e.cancelled, elapsedMs: e.elapsed_ms };
  }
}

export const useJobs = create<JobsState>((set) => ({
  jobs: {},
  order: [],
  add: (id, toolId, files, perFile) => {
    set((s) => ({
      jobs: {
        ...s.jobs,
        [id]: {
          id,
          toolId,
          files,
          tasks: Array.from({ length: perFile ? files.length : 1 }, () => ({
            status: "queued" as const,
          })),
          finished: false,
          cancelled: false,
        },
      },
      order: [id, ...s.order],
    }));
  },
  apply: (e) => {
    set((s) => {
      const job = s.jobs[e.job];
      // Un événement peut arriver avant `add` (course entre l'IPC et
      // l'événement) : on l'ignore plutôt que de créer une tâche fantôme.
      if (!job) return s;
      return { jobs: { ...s.jobs, [e.job]: reduceJob(job, e) } };
    });
  },
  clearFinished: () => {
    set((s) => {
      const keep = s.order.filter((id) => !s.jobs[id]?.finished);
      return {
        order: keep,
        jobs: Object.fromEntries(keep.map((id) => [id, s.jobs[id]] as const)) as Record<string, Job>,
      };
    });
  },
}));
