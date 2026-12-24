import { Icon, type IconName } from "./Icon";

/** One choice of a {@link Segmented} control. */
export interface Segment<T extends string> {
  value: T;
  label: string;
  icon?: IconName;
}

/** A few exclusive choices side by side, for example Table or Tiles. */
export function Segmented<T extends string>({
  options,
  value,
  onChange,
  label,
}: {
  options: Segment<T>[];
  value: T;
  onChange: (value: T) => void;
  label: string;
}) {
  return (
    <div className="seg w-fit" role="group" aria-label={label}>
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          aria-pressed={o.value === value}
          className={o.value === value ? "on" : undefined}
          onClick={() => onChange(o.value)}
        >
          {o.icon && <Icon name={o.icon} />}
          {o.label}
        </button>
      ))}
    </div>
  );
}
