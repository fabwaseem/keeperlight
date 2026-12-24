// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useState } from "react";
import { Dialog, Select, Slider, Switch } from "../../components/ui/controls";
import { Icon } from "../../components/ui/Icon";
import { plural } from "../../lib/format";
import { ipc } from "../../lib/ipc";
import { changeSettings, fail, notify, openPanel, type SettingsTab, useStore } from "../../lib/store";
import {
  FIELD_NAMES,
  fromText,
  loadTemplates,
  saveTemplates,
  type Template,
  toText,
} from "../../lib/templates";

const TABS: SettingsTab[] = ["General", "Culling", "Templates", "Codes", "About"];

export function Settings() {
  const open = useStore((s) => s.panel === "settings");
  const tab = useStore((s) => s.settingsTab);
  const setTab = (settingsTab: SettingsTab) => useStore.setState({ settingsTab });
  return (
    <Dialog open={open} onClose={() => openPanel(null)} title="Settings" width={760}>
      <div className="-m-5 -mt-4 grid h-[480px] grid-cols-[148px_minmax(0,1fr)]">
        <div
          className="grid content-start gap-0.5 border-r border-(--line) p-2"
          role="tablist"
          aria-orientation="vertical"
          aria-label="Settings"
        >
          {TABS.map((t) => (
            <button
              key={t}
              type="button"
              role="tab"
              aria-selected={tab === t}
              tabIndex={tab === t ? 0 : -1}
              className="btn !justify-start"
              data-on={tab === t}
              onClick={() => setTab(t)}
              onKeyDown={(e) => {
                const d = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
                if (!d) return;
                const n = (TABS.indexOf(t) + d + TABS.length) % TABS.length;
                setTab(TABS[n]);
                (e.currentTarget.parentElement?.children[n] as HTMLElement | undefined)?.focus();
              }}
            >
              {t}
            </button>
          ))}
        </div>
        <div className="scroll p-5" role="tabpanel" aria-label={tab}>
          {tab === "General" && <General />}
          {tab === "Culling" && <Culling />}
          {tab === "Templates" && <Templates />}
          {tab === "Codes" && <Codes />}
          {tab === "About" && <About />}
        </div>
      </div>
    </Dialog>
  );
}

const Hint = ({ children }: { children: React.ReactNode }) => (
  <p className="wide dim -mt-1.5 max-w-[56ch]">{children}</p>
);

function General() {
  const s = useStore((x) => x.settings);
  const info = useStore((x) => x.info);
  return (
    <div className="form">
      <span className="lab">Appearance</span>
      <Select
        label="Appearance"
        className="w-44"
        value={s.theme}
        onChange={(t) => changeSettings({ theme: t as typeof s.theme })}
        choices={[
          { value: "system", label: "Same as Windows" },
          { value: "dark", label: "Dark room" },
          { value: "light", label: "Light table" },
        ]}
      />
      <span className="lab">Picture memory</span>
      <Select
        label="Picture memory"
        className="w-44"
        value={String(s.cacheMb)}
        onChange={(v) => changeSettings({ cacheMb: Number(v) })}
        choices={[512, 1024, 2048, 4096, 8192].map((n) => ({
          value: String(n),
          label: n < 1024 ? `${n} MB` : `${n / 1024} GB`,
        }))}
      />
      <Hint>The most memory decoded pictures may use. More keeps more full-size frames ready.</Hint>
      <span className="lab">Thumbnails</span>
      <div className="flex gap-2">
        <Select
          label="Thumbnail cache on disk"
          className="w-44"
          value={String(s.thumbsGb)}
          onChange={(v) => changeSettings({ thumbsGb: Number(v) })}
          choices={[1, 2, 5, 10, 20].map((n) => ({ value: String(n), label: `${n} GB on disk` }))}
        />
        <button
          type="button"
          className="btn line"
          onClick={() =>
            ipc
              .clearThumbnails()
              .then(() => notify("Thumbnails and face results cleared. They are rebuilt when needed."), fail)
          }
        >
          Clear
        </button>
      </div>
      <hr />
      <span className="lab">Your data</span>
      <div className="flex min-w-0 items-center gap-2">
        <span className="clip narrow min-w-0 flex-1 select-text" title={info?.dataDir}>
          {info?.dataDir}
        </span>
        <button type="button" className="btn line" onClick={() => ipc.openPlace("data").catch(fail)}>
          Open
        </button>
      </div>
      <span />
      <button
        type="button"
        className="btn line justify-self-start"
        onClick={() => ipc.exportData().then((p) => p && notify(`Saved to ${p}`), fail)}
      >
        Export all data
      </button>
      <Hint>Marks, templates, codes and settings as one readable JSON file.</Hint>
    </div>
  );
}

function Culling() {
  const s = useStore((x) => x.settings);
  const groups = useStore((x) => x.groups.length);
  return (
    <div className="form">
      <label htmlFor="s-adv">Auto-advance</label>
      <Switch
        id="s-adv"
        label="Auto-advance"
        checked={s.autoAdvance}
        onChange={(autoAdvance) => changeSettings({ autoAdvance })}
      />
      <Hint>Go to the next frame after a pick, reject or star.</Hint>
      <label htmlFor="s-fade">Fade while culling</label>
      <Switch
        id="s-fade"
        label="Fade while culling"
        checked={s.fade}
        onChange={(fade) => changeSettings({ fade })}
      />
      <label htmlFor="s-sub">Include subfolders</label>
      <Switch
        id="s-sub"
        label="Include subfolders"
        checked={s.subfolders}
        onChange={(subfolders) => changeSettings({ subfolders })}
      />
      <Hint>Applies the next time you open a folder.</Hint>
      <hr />
      <label htmlFor="s-xmp">Write XMP sidecars</label>
      <Switch
        id="s-xmp"
        label="Write XMP sidecars"
        checked={s.writeSidecars}
        onChange={(writeSidecars) => changeSettings({ writeSidecars })}
      />
      <Hint>
        Lightroom, Capture One and Bridge read marks from these files. When off, marks stay inside Keeperlight
        only.
      </Hint>
      <span className="lab">Label names</span>
      <Select
        label="Label names"
        className="w-64"
        value={s.labelSet}
        onChange={(v) => changeSettings({ labelSet: v as typeof s.labelSet })}
        choices={[
          { value: "adobe", label: "Red, Yellow, Green (Lightroom)" },
          { value: "bridge", label: "Select, Second, Approved (Bridge)" },
        ]}
      />
      <hr />
      <span className="lab">Burst gap</span>
      <div className="flex items-center gap-3">
        <Slider
          className="w-56"
          value={[s.burstMs]}
          min={200}
          max={6000}
          step={100}
          labels={["Burst gap"]}
          format={(v) => `${v / 1000} seconds`}
          onChange={([burstMs]) => changeSettings({ burstMs })}
        />
        <span className="narrow">{(s.burstMs / 1000).toFixed(1)} s</span>
      </div>
      <span className="lab">Likeness</span>
      <div className="flex items-center gap-3">
        <Slider
          className="w-56"
          value={[s.distance]}
          min={4}
          max={28}
          labels={["How different frames in a burst may look"]}
          onChange={([distance]) => changeSettings({ distance })}
        />
        <span className="narrow">{s.distance < 12 ? "Strict" : s.distance > 20 ? "Loose" : "Normal"}</span>
      </div>
      <Hint>
        {groups ? `${plural(groups, "burst")} in the open folder. ` : ""}Frames within the gap that look alike
        are grouped. Near-identical frames up to a minute apart join too.
      </Hint>
    </div>
  );
}

function Templates() {
  const [list, setList] = useState<Template[] | null>(null);
  const [id, setId] = useState("");
  useEffect(() => {
    loadTemplates().then((t) => {
      setList(t);
      setId(t[0]?.id ?? "");
    }, fail);
  }, []);
  if (!list) return null;
  const save = (l: Template[]) => {
    setList(l);
    saveTemplates(l).catch(fail);
  };
  const cur = list.find((t) => t.id === id);
  const add = () => {
    const t = { id: crypto.randomUUID(), name: `Template ${list.length + 1}`, fields: {} };
    save([...list, t]);
    setId(t.id);
  };
  const change = (p: Partial<Template>) => save(list.map((t) => (t.id === id ? { ...t, ...p } : t)));
  if (!cur)
    return (
      <div className="grid justify-items-start gap-3">
        <p className="max-w-[56ch]">
          A template fills in the captions you repeat: photographer, copyright, client, city. Apply one while
          copying a card or from the info panel.
        </p>
        <button type="button" className="btn go" onClick={add}>
          <Icon name="plus" /> New template
        </button>
      </div>
    );
  return (
    <div className="grid gap-4">
      <div className="flex gap-2">
        <Select
          label="Template"
          className="w-52"
          value={id}
          onChange={setId}
          choices={list.map((t) => ({ value: t.id, label: t.name || "Untitled" }))}
        />
        <button type="button" className="btn line" onClick={add}>
          <Icon name="plus" /> New
        </button>
        <button
          type="button"
          className="btn"
          onClick={() => {
            const rest = list.filter((t) => t.id !== id);
            const old = list;
            save(rest);
            setId(rest[0]?.id ?? "");
            notify(`"${cur.name}" deleted.`, "info", {
              label: "Undo",
              run: () => saveTemplates(old).then(() => setList(old), fail),
            });
          }}
        >
          <Icon name="trash" /> Delete
        </button>
      </div>
      <div className="form">
        <label htmlFor="t-name">Name</label>
        <input
          id="t-name"
          className="field"
          value={cur.name}
          onChange={(e) => change({ name: e.target.value })}
        />
        <hr />
        {FIELD_NAMES.map((f) => (
          <TemplateField
            key={`${id}${f.key}`}
            name={f}
            value={toText(cur.fields[f.key])}
            onSave={(v) => change({ fields: { ...cur.fields, [f.key]: fromText(f.key, v) } })}
          />
        ))}
        <Hint>
          Variables such as {"{date}"}, {"{time}"}, {"{camera}"} and {"{name}"} work here, and so do your
          codes.
        </Hint>
      </div>
    </div>
  );
}
function TemplateField({
  name,
  value,
  onSave,
}: {
  name: { key: string; label: string; rows?: number };
  value: string;
  onSave: (v: string) => void;
}) {
  const [v, setV] = useState(value);
  const p = {
    id: `t-${name.key}`,
    className: "field",
    value: v,
    onChange: (e: { target: { value: string } }) => setV(e.target.value),
    onBlur: () => v !== value && onSave(v),
  };
  return (
    <>
      <label htmlFor={p.id}>{name.label.split(",")[0]}</label>
      {name.rows ? <textarea rows={name.rows} {...p} /> : <input {...p} />}
    </>
  );
}

function Codes() {
  const [text, setText] = useState<string | null>(null);
  const [n, setN] = useState(0);
  useEffect(() => {
    ipc.getNote("codes").then((t) => setText(t ?? ""), fail);
  }, []);
  useEffect(() => {
    if (text === null) return;
    const t = setTimeout(() => {
      ipc.setNote("codes", text).catch(fail);
      ipc.countCodes(text).then(setN, fail);
    }, 300);
    return () => clearTimeout(t);
  }, [text]);
  const load = async () => {
    try {
      const t = await ipc.pickTextFile("Choose a code replacement list");
      if (t !== null) setText(t);
    } catch (e) {
      fail(e);
    }
  };
  return (
    <div className="grid h-full grid-rows-[auto_minmax(0,1fr)_auto] gap-3">
      <p className="max-w-[60ch]">
        Type <b className="font-semibold">\h10\</b> in any caption and it becomes the name you set here. One
        code per line: the code, a tab, then the text. More tabs add alternatives, used as{" "}
        <b className="font-semibold">\h10#2\</b>.
      </p>
      <textarea
        className="field !resize-none"
        aria-label="Code replacements"
        spellCheck={false}
        placeholder={"h10\tLena Ortiz (10)\tOrtiz\nh7\tSam Reed (7)\tReed"}
        value={text ?? ""}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Tab" && !e.shiftKey) {
            e.preventDefault();
            e.currentTarget.setRangeText(
              "\t",
              e.currentTarget.selectionStart,
              e.currentTarget.selectionEnd,
              "end",
            );
            setText(e.currentTarget.value);
          }
        }}
      />
      <div className="flex items-center gap-3">
        <button type="button" className="btn line" onClick={load}>
          Load a text file
        </button>
        <span className="dim">{n ? `${plural(n, "code")} ready` : "No codes yet"}</span>
      </div>
    </div>
  );
}

function About() {
  const info = useStore((s) => s.info);
  const [mem, setMem] = useState("");
  const [update, setUpdate] = useState("");
  useEffect(() => {
    ipc.cacheStats().then(
      (c) =>
        setMem(
          `${Math.round(c.bytes / 1048576)} MB of ${Math.round(c.budget / 1048576)} MB, ${c.fits + c.fulls} pictures`,
        ),
      () => {},
    );
  }, []);
  if (!info) return null;
  return (
    <div className="form">
      <span className="lab">Version</span>
      <span>{info.version}</span>
      {info.updates && (
        <>
          <span className="lab">Updates</span>
          <div className="flex items-center gap-3">
            <button
              type="button"
              className="btn line"
              onClick={() => ipc.checkUpdate().then((v) => setUpdate(v ?? "none"), fail)}
            >
              Check now
            </button>
            {update === "none" && <span className="dim">You have the latest version.</span>}
            {update && update !== "none" && (
              <button type="button" className="btn go" onClick={() => ipc.installUpdate().catch(fail)}>
                Install {update}
              </button>
            )}
          </div>
        </>
      )}
      <span className="lab">Picture memory</span>
      <span>{mem}</span>
      <span className="lab">RAW decoder</span>
      <span>
        {info.rawHelper
          ? "Installed"
          : "Missing. Files without a stored preview cannot be shown. Reinstall to fix this."}
      </span>
      <hr />
      <p className="wide">
        Made by Waseem Anjum.{" "}
        <button type="button" className="btn line" onClick={() => ipc.openPlace("website").catch(fail)}>
          fabwaseem.com
        </button>{" "}
        <button type="button" className="btn line" onClick={() => ipc.openPlace("source").catch(fail)}>
          Source code
        </button>
      </p>
      <p className="wide dim max-w-[56ch] select-text">
        Copyright © 2026 Waseem Anjum. Free software under the GNU AGPL 3.0, without any warranty. Keeperlight
        works offline. It sends no usage data. The RAW decoder keeperlight-raw is a separate program built on
        rawler (LGPL 2.1). Licences of all parts are in THIRD-PARTY.md next to the app.
      </p>
    </div>
  );
}
