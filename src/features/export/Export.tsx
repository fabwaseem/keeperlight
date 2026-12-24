// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useMemo, useState } from "react";
import { Dialog, Select, Slider, Switch } from "../../components/ui/controls";
import { Icon } from "../../components/ui/Icon";
import { PathPicker, TemplateInput } from "../../components/ui/Path";
import { plural } from "../../lib/format";
import {
  type ExportMode,
  type ExportOptions,
  type ExportReport,
  ipc,
  message,
  type Step,
} from "../../lib/ipc";
import { missedMoments, NO_FILTER } from "../../lib/order";
import {
  changeView,
  fail,
  notify,
  openFolder,
  openPanel,
  refreshInfo,
  setFilter,
  show,
  useStore,
} from "../../lib/store";
import { Failures } from "../ingest/Ingest";

const MODES: { value: ExportMode; label: string; hint: string }[] = [
  {
    value: "jpeg",
    label: "JPEG",
    hint: "Made from the largest preview in each file, with the camera's own look. RAW edits are not included.",
  },
  {
    value: "copy",
    label: "Copy originals",
    hint: "RAW, paired JPEG and XMP travel together. Each copy is verified.",
  },
  {
    value: "move",
    label: "Move originals",
    hint: "RAW, paired JPEG and XMP travel together. You can undo the last move.",
  },
];

export function Export() {
  const open = useStore((s) => s.panel === "export");
  return open ? <Form /> : null;
}

function Form() {
  const { order, selected, frames, settings, folder } = useStore();
  const saved = settings.view.export;
  const picks = order.filter((i) => frames[i].pick === 1);
  const rejects = order.filter((i) => frames[i].pick === -1);
  const missed = useMemo(() => missedMoments(frames).length, [frames]);
  const [what, setWhat] = useState(selected.size > 1 ? "selected" : picks.length ? "picks" : "shown");
  const [o, setO] = useState<Omit<ExportOptions, "ids">>({
    mode: "jpeg",
    dest: "",
    name: "{name}",
    job: "",
    start: 1,
    edge: 2560,
    quality: 88,
    metadata: true,
    ...saved,
  });
  const [step, setStep] = useState<Step | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [report, setReport] = useState<ExportReport | null>(null);
  const ids =
    what === "selected"
      ? order.filter((i) => selected.has(i))
      : what === "picks"
        ? picks
        : what === "rejects"
          ? rejects
          : order;
  const change = (p: Partial<typeof o>) => setO((x) => ({ ...x, ...p }));
  const mode = MODES.find((m) => m.value === o.mode) ?? MODES[0];
  const verb = o.mode === "move" ? "Move" : o.mode === "copy" ? "Copy" : "Export";

  const undoMove = async () => {
    try {
      const r = await ipc.undoMove();
      notify(
        r.problems[0] ?? `${plural(r.restored, "file")} moved back.`,
        r.problems.length ? "error" : "info",
      );
      await refreshInfo();
      if (folder) openFolder(folder);
    } catch (e) {
      fail(e);
    }
  };
  const run = async () => {
    changeView({ export: o });
    setBusy(true);
    setError("");
    try {
      const r = await ipc.exportRun({ ...o, ids }, setStep);
      const moved = o.mode === "move" && r.done > 0;
      if (moved) {
        await refreshInfo();
        if (folder) openFolder(folder);
      }
      if (r.failed.length || r.cancelled) {
        setReport(r);
        openPanel("export");
      } else {
        openPanel(null);
        notify(
          `${plural(r.done, "photo")} ${o.mode === "move" ? "moved" : o.mode === "copy" ? "copied" : "exported"}.`,
          "info",
          moved ? { label: "Undo", run: undoMove } : undefined,
        );
      }
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
      setStep(null);
    }
  };

  if (report)
    return (
      <Dialog
        open
        onClose={() => openPanel(null)}
        title={
          report.cancelled ? "Stopped" : `${plural(report.failed.length, "photo")} could not be finished`
        }
        width={520}
        footer={
          <button type="button" className="btn go" onClick={() => openPanel(null)}>
            Close
          </button>
        }
      >
        <div className="grid gap-3">
          <p>{plural(report.done, "photo")} done.</p>
          <Failures list={report.failed} />
        </div>
      </Dialog>
    );
  return (
    <Dialog
      open
      onClose={busy ? undefined : () => openPanel(null)}
      title="Export"
      width={600}
      footer={
        busy ? (
          <>
            <div className="mr-auto grid min-w-0 flex-1 gap-1.5">
              <div
                className="meter"
                role="progressbar"
                aria-label="Export progress"
                aria-valuemin={0}
                aria-valuemax={step?.total ?? 1}
                aria-valuenow={step?.done ?? 0}
              >
                <i style={{ width: `${step ? (step.done / Math.max(1, step.total)) * 100 : 0}%` }} />
              </div>
              <span className="dim narrow clip">
                {step ? `${step.done} of ${step.total}  ${step.name}` : "Starting"}
              </span>
            </div>
            <button type="button" className="btn line" onClick={() => ipc.cancelTask().catch(fail)}>
              Stop
            </button>
          </>
        ) : (
          <>
            {error && (
              <p className="problem mr-auto min-w-0" role="alert">
                <Icon name="warn" />
                {error}
              </p>
            )}
            <button type="button" className="btn" onClick={() => openPanel(null)}>
              Cancel
            </button>
            <button type="button" className="btn go" disabled={!ids.length || !o.dest} onClick={run}>
              {verb} {plural(ids.length, "photo")}
            </button>
          </>
        )
      }
    >
      <fieldset className="form m-0 border-0 p-0" disabled={busy}>
        <span className="lab">Photos</span>
        <Select
          label="Photos"
          className="w-64"
          value={what}
          onChange={setWhat}
          choices={[
            { value: "picks", label: `Picked (${picks.length})` },
            ...(selected.size ? [{ value: "selected", label: `Selected (${selected.size})` }] : []),
            ...(rejects.length ? [{ value: "rejects", label: `Rejected (${rejects.length})` }] : []),
            { value: "shown", label: `Everything shown (${order.length})` },
          ]}
        />
        {what === "picks" && missed > 0 && (
          <p className="wide -mt-1" data-testid="missed-hint">
            {plural(missed, "moment")} {missed === 1 ? "has" : "have"} no pick or star.{" "}
            <button
              type="button"
              className="link"
              onClick={() => {
                openPanel(null);
                setFilter({ ...NO_FILTER, missed: true });
                show("grid");
              }}
            >
              Look at {missed === 1 ? "it" : "them"} first
            </button>
          </p>
        )}
        <span className="lab">As</span>
        <div className="seg justify-self-start">
          {MODES.map((m) => (
            <button
              key={m.value}
              type="button"
              className="btn"
              aria-pressed={o.mode === m.value}
              onClick={() => change({ mode: m.value })}
            >
              {m.label}
            </button>
          ))}
        </div>
        <p className="wide dim -mt-1 max-w-[56ch]">{mode.hint}</p>
        <label htmlFor="e-dst">To</label>
        <PathPicker
          id="e-dst"
          title="Choose where to put them"
          empty="Choose a folder"
          value={o.dest}
          onChange={(dest) => change({ dest })}
        />
        <label htmlFor="e-name" className="self-start pt-1">
          File names
        </label>
        <TemplateInput id="e-name" value={o.name} onChange={(name) => change({ name })} />
        {o.name.includes("{job}") && (
          <>
            <label htmlFor="e-job">Job name</label>
            <input
              id="e-job"
              className="field"
              value={o.job}
              onChange={(e) => change({ job: e.target.value })}
            />
          </>
        )}
        {o.mode === "jpeg" && (
          <>
            <hr />
            <span className="lab">Long edge</span>
            <Select
              label="Long edge"
              className="w-44"
              value={String(o.edge)}
              onChange={(v) => change({ edge: Number(v) })}
              choices={[
                { value: "0", label: "Full size" },
                ...[4096, 3840, 2560, 2048, 1600, 1200].map((n) => ({ value: String(n), label: `${n} px` })),
              ]}
            />
            <span className="lab">Quality</span>
            <div className="flex items-center gap-3">
              <Slider
                className="w-44"
                value={[o.quality]}
                min={50}
                max={100}
                labels={["Quality"]}
                onChange={([quality]) => change({ quality })}
              />
              <span className="narrow">{o.quality}</span>
            </div>
            <label htmlFor="e-meta">Include metadata</label>
            <Switch
              id="e-meta"
              label="Include camera data, caption, stars and label"
              checked={o.metadata}
              onChange={(metadata) => change({ metadata })}
            />
          </>
        )}
      </fieldset>
    </Dialog>
  );
}
