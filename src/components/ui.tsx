import type { ButtonHTMLAttributes, ReactNode } from 'react';
import { TriangleAlert } from 'lucide-react';

export type Tone = 'neutral' | 'ok' | 'warn' | 'bad' | 'info';

const BADGE_TONES: Record<Tone, string> = {
  neutral: 'bg-raised text-mute',
  ok: 'bg-ok/15 text-ok',
  warn: 'bg-warn/15 text-warn',
  bad: 'bg-bad/15 text-bad',
  info: 'bg-brand/30 text-brand-soft',
};

export function Badge({ tone = 'neutral', children }: { tone?: Tone; children: ReactNode }) {
  return (
    <span
      className={`inline-flex shrink-0 items-center gap-1 rounded px-2 py-0.5 text-xs font-semibold whitespace-nowrap ${BADGE_TONES[tone]}`}
    >
      {children}
    </span>
  );
}

type ButtonVariant = 'primary' | 'secondary' | 'danger';

const BUTTON_VARIANTS: Record<ButtonVariant, string> = {
  primary: 'bg-brand text-white enabled:hover:bg-brand-hover',
  secondary: 'bg-raised text-ink enabled:hover:bg-line',
  danger: 'bg-danger text-white enabled:hover:bg-danger-hover',
};

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: 'sm' | 'md' | 'lg';
}

const BUTTON_SIZES = {
  sm: 'h-9 px-3 text-[13px]',
  md: 'h-10 px-4 text-sm',
  lg: 'h-12 px-6 text-base',
};

export function Button({
  variant = 'secondary',
  size = 'md',
  className = '',
  ...rest
}: ButtonProps) {
  return (
    <button
      type="button"
      className={`inline-flex shrink-0 items-center justify-center gap-2 rounded-md font-semibold whitespace-nowrap transition-colors disabled:cursor-not-allowed disabled:opacity-45 ${BUTTON_VARIANTS[variant]} ${BUTTON_SIZES[size]} ${className}`}
      {...rest}
    />
  );
}

export function PageHeader({
  title,
  note,
  children,
}: {
  title: string;
  note: string;
  children?: ReactNode;
}) {
  return (
    <header className="flex flex-wrap items-end justify-between gap-x-6 gap-y-3">
      <div className="min-w-0">
        <h1 className="text-[28px] leading-tight font-semibold">{title}</h1>
        <p className="mt-1 text-mute">{note}</p>
      </div>
      {children && <div className="flex flex-wrap items-center gap-2">{children}</div>}
    </header>
  );
}

export function Section({
  title,
  note,
  actions,
  children,
}: {
  title: string;
  note?: ReactNode;
  actions?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="rounded-lg bg-panel p-5">
      <div className="flex flex-wrap items-start justify-between gap-x-6 gap-y-3">
        <div className="min-w-0 flex-1 basis-72">
          <h2 className="text-lg leading-snug font-semibold">{title}</h2>
          {note && <p className="mt-0.5 max-w-[72ch] text-[13px] text-mute">{note}</p>}
        </div>
        {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
      </div>
      <div className="mt-4">{children}</div>
    </section>
  );
}

export function Switch({
  checked,
  label,
  onChange,
  disabled = false,
}: {
  checked: boolean;
  label: string;
  onChange: (next: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`relative h-6 w-11 shrink-0 rounded-full transition-colors disabled:cursor-default disabled:opacity-60 after:content-[''] after:absolute after:-inset-y-2.5 after:-inset-x-1 ${
        checked ? 'bg-brand hover:bg-brand-hover' : 'bg-[#55555e] hover:bg-[#666670]'
      }`}
    >
      <span
        className={`absolute top-[3px] left-[3px] h-[18px] w-[18px] rounded-full bg-white transition-transform ${
          checked ? 'translate-x-5' : ''
        }`}
      />
    </button>
  );
}

/** One setting per line: name and effect on the left, its control on the right. */
export function SettingRow({
  title,
  note,
  badge,
  children,
}: {
  title: string;
  note: ReactNode;
  badge?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="flex items-center justify-between gap-6 border-t border-line py-3.5 first:border-t-0 first:pt-0 last:pb-0">
      <div className="min-w-0">
        <div className="flex flex-wrap items-center gap-2">
          <p className="font-semibold">{title}</p>
          {badge}
        </div>
        <p className="mt-0.5 max-w-[72ch] text-[13px] text-mute">{note}</p>
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

export function Notice({ tone, children }: { tone: 'warn' | 'bad'; children: ReactNode }) {
  return (
    <div
      className={`flex items-start gap-2 rounded-md px-3 py-2 text-[13px] ${
        tone === 'bad' ? 'bg-bad/12 text-bad' : 'bg-warn/12 text-warn'
      }`}
    >
      <TriangleAlert className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
      <span className="min-w-0">{children}</span>
    </div>
  );
}

export function Empty({ children }: { children: ReactNode }) {
  return <p className="rounded-md bg-ground px-6 py-8 text-center text-mute">{children}</p>;
}

export function Code({ children }: { children: ReactNode }) {
  return (
    <code className="rounded bg-raised px-1.5 py-0.5 font-mono text-xs text-ink">{children}</code>
  );
}

export function Table({ head, children }: { head: ReactNode[]; children: ReactNode }) {
  return (
    <div className="-mx-5 overflow-x-auto px-5">
      <table className="w-full text-left text-[13px]">
        <thead>
          <tr className="text-mute">
            {head.map((cell, i) => (
              <th key={i} className="pr-4 pb-2 font-normal whitespace-nowrap last:pr-0">
                {cell}
              </th>
            ))}
          </tr>
        </thead>
        <tbody className="[&_td]:border-t [&_td]:border-line [&_td]:py-2.5 [&_td]:pr-4 [&_td:last-child]:pr-0">
          {children}
        </tbody>
      </table>
    </div>
  );
}

export interface ChartSeries {
  values: Array<number | null>;
  color: string;
  fill?: boolean;
}

/** Right-aligned time series: the newest sample sits on the right edge, gaps stay gaps. */
export function LineChart({
  series,
  max,
  slots,
  label,
  className = '',
}: {
  series: ChartSeries[];
  max: number;
  slots: number;
  label: string;
  className?: string;
}) {
  const W = 1000;
  const H = 100;
  const x = (i: number, n: number) => ((slots - n + i) / (slots - 1)) * W;
  const y = (v: number) => H - (Math.min(v, max) / max) * H;

  return (
    <svg
      viewBox={`0 0 ${W} ${H}`}
      preserveAspectRatio="none"
      role="img"
      aria-label={label}
      className={`block w-full overflow-visible ${className}`}
    >
      {[0, 0.5, 1].map((t) => (
        <line
          key={t}
          x1="0"
          x2={W}
          y1={H * t}
          y2={H * t}
          stroke="var(--color-line)"
          vectorEffect="non-scaling-stroke"
        />
      ))}
      {series.map((s, idx) => {
        const n = s.values.length;
        const runs: Array<Array<[number, number]>> = [];
        let run: Array<[number, number]> = [];
        s.values.forEach((v, i) => {
          if (v === null) {
            if (run.length) runs.push(run);
            run = [];
          } else {
            run.push([x(i, n), y(v)]);
          }
        });
        if (run.length) runs.push(run);

        return (
          <g key={idx}>
            {runs.map((points, r) => {
              const first = points[0];
              const last = points[points.length - 1];
              if (!first || !last) return null;
              // A lone sample still needs a visible mark.
              const line =
                points.length === 1
                  ? `M${first[0] - 3},${first[1]}L${first[0]},${first[1]}`
                  : `M${points.map((p) => p.map((c) => c.toFixed(1)).join(',')).join('L')}`;
              return (
                <g key={r}>
                  {s.fill && points.length > 1 && (
                    <path d={`${line}L${last[0]},${H}L${first[0]},${H}Z`} fill={s.color} opacity="0.22" />
                  )}
                  <path
                    d={line}
                    fill="none"
                    stroke={s.color}
                    strokeWidth="2"
                    strokeLinejoin="round"
                    strokeLinecap="round"
                    vectorEffect="non-scaling-stroke"
                  />
                </g>
              );
            })}
            {s.values.map((v, i) =>
              v === null ? (
                <line
                  key={i}
                  x1={x(i, n)}
                  x2={x(i, n)}
                  y1={H - 14}
                  y2={H}
                  stroke="var(--color-bad)"
                  strokeWidth="3"
                  vectorEffect="non-scaling-stroke"
                />
              ) : null,
            )}
          </g>
        );
      })}
    </svg>
  );
}
