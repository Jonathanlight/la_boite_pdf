import { useTranslation } from "react-i18next";

import { bridge } from "@/lib/bridge";
import { baseName } from "@/stores/ui";
import { useJobs, type Job, type TaskState } from "@/stores/jobs";

import { Icon, ICONS } from "./Icon";
import { JobReport } from "./JobReport";

function TaskRow({ file, task }: { file: string; task: TaskState }) {
  const { t } = useTranslation();
  const pct = task.status === "running" && task.total > 0 ? (task.done / task.total) * 100 : 0;
  return (
    <li className="flex flex-col gap-1.5 py-2">
      <div className="flex items-center gap-2 text-[13px]">
        {task.status === "succeeded" && <Icon d={ICONS.check} size={14} className="shrink-0 text-success" label={t("jobs.done")} />}
        {task.status === "failed" && <Icon d={ICONS.alert} size={14} className="shrink-0 text-danger" />}
        {(task.status === "queued" || task.status === "running") && (
          <span className="size-3.5 shrink-0 animate-spin rounded-full border-2 border-line-strong border-t-accent" aria-hidden="true" />
        )}
        <span className="truncate" title={file}>{baseName(file)}</span>
        {task.status === "succeeded" && task.outputs[0] && (
          <button
            type="button"
            onClick={() => void bridge.revealInFolder(task.outputs[0] ?? "")}
            className="ml-auto shrink-0 text-xs font-medium text-accent-text hover:underline"
          >
            {t("jobs.reveal")}
          </button>
        )}
      </div>
      {task.status === "running" && (
        <div className="h-1 overflow-hidden rounded-full bg-sunken" role="progressbar" aria-valuenow={Math.round(pct)} aria-valuemin={0} aria-valuemax={100}>
          <div className="h-full rounded-full bg-accent transition-[width] duration-200" style={{ width: `${pct}%` }} />
        </div>
      )}
      {task.status === "failed" && (
        <p className="text-xs text-danger">{t(`errors.${task.error.code}`, { defaultValue: task.error.message })}</p>
      )}
      {task.status === "succeeded" && task.reports.map((r, i) => <JobReport key={i} report={r} />)}
      {task.status === "succeeded" &&
        task.warnings.map((w) => (
          <p key={w} className="text-xs text-warning">{t(`warnings.${w}`, { defaultValue: w })}</p>
        ))}
    </li>
  );
}

function JobCard({ job }: { job: Job }) {
  const { t } = useTranslation();
  const ok = job.tasks.filter((x) => x.status === "succeeded").length;
  const ko = job.tasks.filter((x) => x.status === "failed").length;
  return (
    <section className="animate-in rounded-xl border border-line bg-surface px-3.5 py-2.5">
      <header className="flex items-center gap-2">
        <h3 className="text-[13px] font-semibold">{t(`tools.${job.toolId}.name`)}</h3>
        {job.finished ? (
          <span className="ml-auto text-xs text-subtle">
            {job.cancelled
              ? t("jobs.cancelled")
              : t("jobs.summary", { ok, ko, s: ((job.elapsedMs ?? 0) / 1000).toFixed(1) })}
          </span>
        ) : (
          <button
            type="button"
            onClick={() => void bridge.cancelJob(job.id)}
            className="ml-auto text-xs font-medium text-muted hover:text-danger"
          >
            {t("jobs.cancel")}
          </button>
        )}
      </header>
      <ul className="divide-y divide-line">
        {job.tasks.map((task, i) => (
          <TaskRow key={i} file={job.files[i] ?? job.files[0] ?? ""} task={task} />
        ))}
      </ul>
    </section>
  );
}

export function JobQueue({ toolId }: { toolId?: string }) {
  const { t } = useTranslation();
  const { jobs, order, clearFinished } = useJobs();
  const visible = order.map((id) => jobs[id]).filter((j): j is Job => !!j && (!toolId || j.toolId === toolId));
  if (visible.length === 0) return null;
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center">
        <h2 className="text-sm font-semibold">{t("jobs.title")}</h2>
        {visible.some((j) => j.finished) && (
          <button type="button" onClick={clearFinished} className="ml-auto text-xs text-subtle hover:text-ink">
            {t("jobs.clear")}
          </button>
        )}
      </div>
      {visible.map((job) => (
        <JobCard key={job.id} job={job} />
      ))}
    </div>
  );
}
