// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useMemo, useRef, useState } from "react";
import { Dialog, Select, Switch } from "../../components/ui/controls";
import { Icon } from "../../components/ui/Icon";
import { PathPicker, TemplateInput } from "../../components/ui/Path";
import { bytes, num, plural } from "../../lib/format";
import {
  type IngestOptions,
  type IngestPreview,
  type IngestProgress,
  type IngestReport,
  ipc,
  message,
  type Volume,
} from "../../lib/ipc";
import { changeView, fail, openFolder, openPanel, useStore } from "../../lib/store";
import { loadTemplates, type Template } from "../../lib/templates";

const START: IngestOptions = {
  source: "",
  dest: "",
  second: null,
  folder: "{yyyy}-{mm}-{dd} {job}",
  name: "{yyyy}{mm}{dd}_{seq:4}",
  job: "",
  start: 1,
  skipKnown: true,
  fields: {},
};

export function Ingest() {
  const open = useStore((s) => s.panel === "ingest");
  const [running, setRunning] = useState(false);
  return open || running ? <Form running={running} setRunning={setRunning} /> : null;
}

function Form({ running, setRunning }: { running: boolean; setRunning: (v: boolean) => void }) {
  const saved = useStore((s) => s.settings.view.ingest);
  const [o, setO] = useState<IngestOptions>({
    ...START,
    ...saved,
    source: "",
    job: "",
    start: 1,
    fields: {},
  });
  const [volumes, setVolumes] = useState<Volume[]>([]);
  const [templates, setTemplates] = useState<Template[]>([]);
  const [template, setTemplate] = useState("");
  const [preview, setPreview] = useState<IngestPreview | null>(null);
  const [scanning, setScanning] = useState(false);
  const [error, setError] = useState("");
  const [progress, setProgress] = useState<IngestProgress | null>(null);
  const [report, setReport] = useState<IngestReport | null>(null);
  const [started, setStarted] = useState(0);
  // Another card may sit at the same drive letter as last time, so look again once.
  const first = useRef(true);
  const change = (p: Partial<IngestOptions>) => {
    setO((x) => ({ ...x, ...p }));
    setError("");
  };

  useEffect(() => {
    loadTemplates().then(setTemplates, fail);
    ipc.volumes().then((v) => {
      setVolumes(v);
      const card = v.find((x) => x.camera);
      if (card) setO((x) => (x.source ? x : { ...x, source: card.path }));
    }, fail);
  }, []);
  const options = useMemo(
    () => ({ ...o, fields: templates.find((t) => t.id === template)?.fields ?? {} }),
    [o, templates, template],
  );
  useEffect(() => {
    if (!options.source || !options.dest || running || report) {
      setPreview(null);
      return;
    }
    let live = true;
    setScanning(true);
    const t = setTimeout(() => {
      ipc
        .ingestPreview(options, first.current)
        .then(
          (p) => {
            first.current = false;
            if (live) setPreview(p);
          },
          (e) => live && setError(message(e)),
        )
        .finally(() => live && setScanning(false));
    }, 250);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [options, running, report]);

  const run = async () => {
    const { folder, name, dest, second, skipKnown } = o;
    changeView({ ingest: { folder, name, dest, second, skipKnown } });
    setRunning(true);
    setStarted(performance.now());
    setError("");
    try {
      setReport(await ipc.ingestRun(options, setProgress));
    } catch (e) {
      setError(message(e));
    } finally {
      setRunning(false);
      setProgress(null);
    }
  };
  const problems = scanning ? [] : [...(preview?.problems ?? []), ...(error ? [error] : [])];
  const close = () => !running && openPanel(null);
  const ready = preview && preview.shots > 0 && !preview.problems.length && !scanning;

  if (report)
    return (
      <Done
        r={report}
        onClose={close}
        onOpen={() => {
          openPanel(null);
          if (report.open) openFolder(report.open);
        }}
      />
    );
  if (running)
    return (
      <Dialog
        open
        title="Copying from card"
        width={520}
        footer={
          <button type="button" className="btn line" onClick={() => ipc.cancelTask().catch(fail)}>
            Stop after this file
          </button>
        }
      >
        <Working p={progress} started={started} />
      </Dialog>
    );
  return (
    <Dialog
      open
      onClose={close}
      title="Copy from card"
      width={680}
      footer={
        <>
          <div className={problems.length ? "mr-auto min-w-0" : "hidden"}>
            {problems.map((p) => (
              <p key={p} className="problem" role="alert">
                <Icon name="warn" />
                {p}
              </p>
            ))}
          </div>
          <span className={problems.length ? "hidden" : "dim mr-auto shrink-0"} aria-live="polite">
            {scanning
              ? "Reading the card"
              : preview
                ? preview.shots
                  ? `${plural(preview.shots, "photo")}, ${bytes(preview.bytes)}${preview.known ? `. ${num(preview.known)} copied before` : ""}`
                  : preview.known
                    ? `All ${num(preview.known)} photos were copied before`
                    : "No photos found there"
                : "Choose where to copy from and to"}
          </span>
          <button type="button" className="btn" onClick={close}>
            Cancel
          </button>
          <button type="button" className="btn go" disabled={!ready} onClick={run}>
            Copy and verify
          </button>
        </>
      }
    >
      <div className="form">
        <label htmlFor="i-src">From</label>
        <PathPicker
          id="i-src"
          title="Choose the card or folder to copy from"
          empty="No card found. Choose a folder"
          value={o.source}
          onChange={(source) => change({ source })}
        />
        {volumes.length > 1 && (
          <div className="wide flex flex-wrap gap-1">
            {volumes.map((v) => (
              <button
                key={v.path}
                type="button"
                className="btn line"
                aria-pressed={o.source === v.path}
                onClick={() => change({ source: v.path })}
              >
                <Icon name="card" /> {v.label || "Card"} ({v.path.slice(0, 2)})
              </button>
            ))}
          </div>
        )}
        <label htmlFor="i-dst">To</label>
        <PathPicker
          id="i-dst"
          title="Choose where photos go"
          empty="Choose a folder"
          value={o.dest}
          onChange={(dest) => change({ dest })}
        />
        <label htmlFor="i-two">And also to</label>
        <div className="flex min-w-0 gap-1">
          <div className="min-w-0 flex-1">
            <PathPicker
              id="i-two"
              title="Choose a second place"
              empty="Optional second copy, best on another drive"
              value={o.second ?? ""}
              onChange={(second) => change({ second })}
            />
          </div>
          {o.second && (
            <button
              type="button"
              className="btn icon"
              aria-label="Remove second copy"
              onClick={() => change({ second: null })}
            >
              <Icon name="close" />
            </button>
          )}
        </div>
        <hr />
        <label htmlFor="i-job">Job name</label>
        <input
          id="i-job"
          className="field"
          placeholder="Used wherever {job} appears"
          value={o.job}
          onChange={(e) => change({ job: e.target.value })}
        />
        <label htmlFor="i-dir" className="self-start pt-1">
          Folders
        </label>
        <TemplateInput id="i-dir" slash value={o.folder} onChange={(folder) => change({ folder })} />
        <label htmlFor="i-name" className="self-start pt-1">
          File names
        </label>
        <TemplateInput id="i-name" value={o.name} onChange={(name) => change({ name })} />
        <label htmlFor="i-seq">Numbers start at</label>
        <input
          id="i-seq"
          className="field !w-24"
          type="number"
          min={0}
          max={999999}
          value={o.start}
          onChange={(e) => change({ start: Math.max(0, Math.min(999999, Number(e.target.value) || 0)) })}
        />
        <span className="lab">Metadata</span>
        <Select
          label="Metadata template"
          className="w-64"
          value={template}
          onChange={setTemplate}
          choices={[
            { value: "", label: templates.length ? "None" : "None. Make templates in Settings" },
            ...templates.map((t) => ({ value: t.id, label: t.name })),
          ]}
        />
        <label htmlFor="i-known">Skip known photos</label>
        <Switch
          id="i-known"
          label="Skip photos copied before"
          checked={o.skipKnown}
          onChange={(skipKnown) => change({ skipKnown })}
        />
        {preview && preview.examples.length > 0 && (
          <>
            <span className="lab self-start">Result</span>
            <ul className="narrow m-0 grid list-none gap-1 p-0">
              {preview.examples.map(([a, b]) => (
                <li key={a} className="flex gap-2">
                  <span className="dim">{a}</span>
                  <span aria-hidden="true">→</span>
                  <span className="clip" title={b}>
                    {b}
                  </span>
                </li>
              ))}
            </ul>
          </>
        )}
      </div>
    </Dialog>
  );
}

function Working({ p, started }: { p: IngestProgress | null; started: number }) {
  const part = p?.totalBytes ? p.bytes / p.totalBytes : 0;
  const secs = (performance.now() - started) / 1000;
  const left = part > 0.03 ? Math.round((secs / part) * (1 - part)) : null;
  return (
    <div className="grid gap-3">
      <div
        className="meter"
        role="progressbar"
        aria-label="Copy progress"
        aria-valuenow={Math.round(part * 100)}
        aria-valuemin={0}
        aria-valuemax={100}
      >
        <i style={{ width: `${part * 100}%` }} />
      </div>
      <p className="flex justify-between">
        <span>{p ? `${num(p.done)} of ${num(p.total)} photos` : "Starting"}</span>
        <span className="dim">
          {left === null
            ? ""
            : left > 90
              ? `About ${Math.round(left / 60)} minutes left`
              : left === 1
                ? "About a second left"
                : `About ${left} seconds left`}
        </span>
      </p>
      <p className="dim narrow clip">{p?.name || "\u00a0"}</p>
      <p className="dim">
        Each file is read back from the destination and compared with the card before it counts as copied.
      </p>
    </div>
  );
}

export function Failures({ list }: { list: [string, string][] }) {
  if (!list.length) return null;
  return (
    <div className="scroll grid max-h-52 gap-2">
      {list.map(([n, e]) => (
        <p key={n + e} className="problem">
          <Icon name="warn" />
          <span>
            {n}: {e}
          </span>
        </p>
      ))}
    </div>
  );
}

function Done({ r, onClose, onOpen }: { r: IngestReport; onClose: () => void; onOpen: () => void }) {
  const bad = r.failed.length;
  return (
    <Dialog
      open
      onClose={onClose}
      title={
        bad
          ? `${plural(bad, "photo")} could not be copied`
          : r.cancelled
            ? "Copy stopped"
            : "Copied and verified"
      }
      width={520}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Close
          </button>
          {r.open && (
            <button type="button" className="btn go" onClick={onOpen}>
              Start culling
            </button>
          )}
        </>
      }
    >
      <div className="grid gap-3">
        <p>
          {plural(r.copied, "photo")} copied ({bytes(r.bytes)}). Every copy matches the card by checksum.
          {r.alreadyThere > 0 && ` ${num(r.alreadyThere)} were already there.`}
        </p>
        {bad > 0 || r.cancelled ? <p>Do not format the card yet.</p> : null}
        <Failures list={r.failed} />
      </div>
    </Dialog>
  );
}
