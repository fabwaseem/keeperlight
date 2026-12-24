// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Icon } from "../../components/ui/Icon";
import { chooseFolder, openSample } from "../../lib/commands";
import { baseName, plural } from "../../lib/format";
import { ipc } from "../../lib/ipc";
import { fail, openFolder, openPanel, refreshInfo, useStore } from "../../lib/store";

export function Start() {
  const { info, openError } = useStore();
  const recents = info?.recents ?? [];
  const forget = (path: string) => ipc.forgetRecent(path).then(refreshInfo).catch(fail);
  return (
    <div className="start">
      <div className="grid content-start gap-4">
        <h1>Open a shoot and start picking</h1>
        <p className="dim max-w-[44ch]">
          Keeperlight shows the previews your camera already stored, so there is nothing to import. Your
          photos are never changed. Marks go into XMP files next to them.
        </p>
        {openError && (
          <p className="problem" role="alert">
            <Icon name="warn" />
            {openError.text}
          </p>
        )}
        <div className="flex flex-wrap gap-2">
          <button type="button" className="btn go" onClick={chooseFolder}>
            <Icon name="folder" /> Open folder or card
          </button>
          <button type="button" className="btn line" onClick={() => openPanel("ingest")}>
            <Icon name="card" /> Copy from card
          </button>
        </div>
        <p className="dim">You can also drop a folder anywhere in this window.</p>
      </div>
      <div className="grid content-start gap-2">
        <h2>{recents.length ? "Recent folders" : "New here?"}</h2>
        {recents.length ? (
          <ul className="m-0 list-none p-0">
            {recents.slice(0, 7).map((r) => (
              <li key={r.path} className="flex items-center">
                <button
                  type="button"
                  className="row"
                  disabled={!r.available}
                  onClick={() => openFolder(r.path)}
                >
                  <span className="grid min-w-0 flex-1">
                    <span className="clip">{baseName(r.path)}</span>
                    <span className="clip dim narrow">
                      {r.available ? r.path : "Not connected right now"}
                    </span>
                  </span>
                  <span className="dim narrow">{plural(r.frames, "frame")}</span>
                </button>
                <button
                  type="button"
                  className="btn icon dim"
                  aria-label={`Remove ${baseName(r.path)} from this list`}
                  title="Remove from this list"
                  onClick={() => forget(r.path)}
                >
                  <Icon name="close" size={14} />
                </button>
              </li>
            ))}
          </ul>
        ) : (
          <p className="dim max-w-[52ch]">
            Try the 32 sample pictures first: bursts, missed focus and a group portrait in which somebody
            always blinks. Press D there to see a shortlist of the whole shoot.
          </p>
        )}
        {!recents.some((r) => baseName(r.path) === "Sample shoot") && (
          <button
            type="button"
            className={`btn justify-self-start ${recents.length ? "dim" : "line"}`}
            onClick={openSample}
          >
            Open the sample shoot
          </button>
        )}
      </div>
    </div>
  );
}
