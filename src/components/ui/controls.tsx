// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Dialog as D } from "@base-ui/react/dialog";
import { Menu as M } from "@base-ui/react/menu";
import { Select as S } from "@base-ui/react/select";
import { Slider as Sl } from "@base-ui/react/slider";
import { Switch as Sw } from "@base-ui/react/switch";
import { Tooltip as T } from "@base-ui/react/tooltip";
import { type ButtonHTMLAttributes, type ReactElement, type ReactNode, useRef } from "react";
import { Icon, type IconName } from "./Icon";
import { Notes } from "./Notes";

export function Tip({ text, keys, children }: { text: ReactNode; keys?: string; children: ReactElement }) {
  return (
    <T.Root>
      <T.Trigger render={children} delay={450} />
      <T.Portal>
        <T.Positioner sideOffset={6} className="z-50">
          <T.Popup className="tip">
            {text}
            {keys && <kbd>{keys}</kbd>}
          </T.Popup>
        </T.Positioner>
      </T.Portal>
    </T.Root>
  );
}

interface IconButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  icon: IconName;
  label: string;
  keys?: string;
  on?: boolean;
}
export function IconButton({ icon, label, keys, on, className = "", ...p }: IconButtonProps) {
  return (
    <Tip text={label} keys={keys}>
      <button type="button" className={`btn icon ${className}`} aria-label={label} aria-pressed={on} {...p}>
        <Icon name={icon} />
      </button>
    </Tip>
  );
}

export function Dialog({
  open,
  onClose,
  title,
  width,
  children,
  footer,
  reading,
}: {
  open: boolean;
  /** Only text inside: the text itself takes the focus, so arrow keys scroll it. */
  reading?: boolean;
  /** Left out while work runs that only its own button may stop. */
  onClose?: () => void;
  title: string;
  width?: number;
  children: ReactNode;
  footer?: ReactNode;
}) {
  const popup = useRef<HTMLDivElement>(null);
  // The first thing to fill in or choose, not the close button.
  const first = () =>
    popup.current?.querySelector<HTMLElement>(
      ".body :is(input, textarea, button, [role=tab][aria-selected=true]):not(:disabled)",
    ) ??
    popup.current?.querySelector<HTMLElement>(".body[tabindex]") ??
    true;
  return (
    <D.Root open={open} onOpenChange={(o) => !o && onClose?.()} modal="trap-focus" disablePointerDismissal>
      <D.Portal>
        <D.Backdrop className="shade z-40" />
        <D.Popup
          ref={popup}
          initialFocus={first}
          className="dialog z-40"
          style={{ "--w": `${width ?? 640}px` } as React.CSSProperties}
        >
          <header>
            <D.Title>{title}</D.Title>
            {open && <Notes place="dialog" />}
            {onClose && (
              <D.Close className="btn icon" aria-label="Close">
                <Icon name="close" />
              </D.Close>
            )}
          </header>
          <div className="body" tabIndex={reading ? 0 : undefined}>
            {children}
          </div>
          {footer && <footer>{footer}</footer>}
        </D.Popup>
      </D.Portal>
    </D.Root>
  );
}

export interface Choice {
  value: string;
  label: string;
}
export function Select({
  value,
  onChange,
  choices,
  label,
  className = "",
  id,
  release,
}: {
  value: string;
  onChange: (v: string) => void;
  /** After a mouse choice, hand the keyboard back to culling instead of keeping it here. */
  release?: boolean;
  choices: Choice[];
  label: string;
  className?: string;
  id?: string;
}) {
  return (
    <S.Root value={value} onValueChange={(v) => v !== null && onChange(v as string)} items={choices}>
      <S.Trigger className={`select ${className}`} aria-label={label} id={id}>
        <S.Value />
        <Icon name="down" size={14} />
      </S.Trigger>
      <S.Portal>
        <S.Positioner className="z-50" sideOffset={4} alignItemWithTrigger={false}>
          <S.Popup
            className="pop"
            finalFocus={(by) => {
              if (!release || by === "keyboard") return true;
              (document.activeElement as HTMLElement | null)?.blur();
              return false;
            }}
          >
            <S.List>
              {choices.map((c) => (
                <S.Item key={c.value} value={c.value} className="item">
                  <S.ItemText className="clip">{c.label}</S.ItemText>
                  <S.ItemIndicator className="end">
                    <Icon name="check" size={14} />
                  </S.ItemIndicator>
                </S.Item>
              ))}
            </S.List>
          </S.Popup>
        </S.Positioner>
      </S.Portal>
    </S.Root>
  );
}

export function Menu({ trigger, children }: { trigger: ReactElement; children: ReactNode }) {
  return (
    <M.Root>
      <M.Trigger render={trigger} />
      <M.Portal>
        <M.Positioner className="z-50" sideOffset={4} align="start">
          <M.Popup
            className="pop"
            finalFocus={(by) => {
              if (by === "keyboard") return true;
              (document.activeElement as HTMLElement | null)?.blur();
              return false;
            }}
          >
            {children}
          </M.Popup>
        </M.Positioner>
      </M.Portal>
    </M.Root>
  );
}
export function MenuItem({
  onClick,
  keys,
  disabled,
  children,
}: {
  onClick: () => void;
  keys?: string;
  disabled?: boolean;
  children: ReactNode;
}) {
  return (
    <M.Item className="item" onClick={onClick} disabled={disabled}>
      {children}
      {keys && <kbd>{keys}</kbd>}
    </M.Item>
  );
}
export const MenuRule = () => <M.Separator className="rule" />;

export function Switch({
  checked,
  onChange,
  label,
  id,
  disabled,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  id?: string;
  disabled?: boolean;
}) {
  return (
    <Sw.Root
      className="switch"
      checked={checked}
      onCheckedChange={onChange}
      aria-label={label}
      id={id}
      disabled={disabled}
    >
      <Sw.Thumb />
    </Sw.Root>
  );
}

export function Slider({
  value,
  onChange,
  min,
  max,
  step = 1,
  labels,
  format,
  className = "",
}: {
  value: number[];
  onChange: (v: number[]) => void;
  min: number;
  max: number;
  step?: number;
  labels: string[];
  format?: (n: number) => string;
  className?: string;
}) {
  return (
    <Sl.Root
      value={value}
      onValueChange={(v) => onChange(Array.isArray(v) ? [...v] : [v as number])}
      min={min}
      max={max}
      step={step}
      className={className}
    >
      <Sl.Control className="slider">
        <Sl.Track className="track">
          <Sl.Indicator className="fill" />
          {value.map((_, i) => (
            <Sl.Thumb
              key={labels[i]}
              index={i}
              className="thumb"
              getAriaLabel={() => labels[i]}
              getAriaValueText={format ? (_f, v) => format(v) : undefined}
            />
          ))}
        </Sl.Track>
      </Sl.Control>
    </Sl.Root>
  );
}
