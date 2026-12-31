import { useId, type ComponentProps, type ReactNode } from "react";
import { Checkbox as CheckboxPrimitive, Switch as SwitchPrimitive } from "radix-ui";
import { Check } from "lucide-react";
import { cn } from "../../lib/utils";

export function Checkbox({ className, ...props }: ComponentProps<typeof CheckboxPrimitive.Root>) {
  return (
    <CheckboxPrimitive.Root
      className={cn(
        "nokey flex size-4 shrink-0 items-center justify-center rounded-sm border border-border-strong bg-field text-primary-foreground transition-colors duration-100 hover:enabled:border-subtle disabled:opacity-50 data-[state=checked]:border-primary data-[state=checked]:bg-primary",
        className,
      )}
      {...props}
    >
      <CheckboxPrimitive.Indicator>
        <Check className="size-3" strokeWidth={3} />
      </CheckboxPrimitive.Indicator>
    </CheckboxPrimitive.Root>
  );
}

export function Switch({ className, ...props }: ComponentProps<typeof SwitchPrimitive.Root>) {
  return (
    <SwitchPrimitive.Root
      className={cn(
        "nokey inline-flex h-5 w-9 shrink-0 items-center rounded-full border border-border-strong bg-field px-0.5 transition-colors duration-100 disabled:opacity-50 data-[state=checked]:border-primary data-[state=checked]:bg-primary",
        className,
      )}
      {...props}
    >
      <SwitchPrimitive.Thumb className="block size-3.5 rounded-full bg-muted transition-transform duration-100 data-[state=checked]:translate-x-4 data-[state=checked]:bg-primary-foreground" />
    </SwitchPrimitive.Root>
  );
}

interface CheckFieldProps {
  id?: string;
  label: ReactNode;
  hint?: ReactNode;
  /** Shown after the label, outside of it so that a click on it does not tick the box. */
  help?: ReactNode;
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
}

/** A box to tick, its label and what it does. */
export function CheckField({ id, label, hint, help, checked, onCheckedChange }: CheckFieldProps) {
  const auto = useId();
  const boxId = id ?? auto;
  return (
    <div className="flex gap-2.5">
      <Checkbox
        id={boxId}
        checked={checked}
        onCheckedChange={(v) => onCheckedChange(v === true)}
        aria-describedby={hint ? `${boxId}-hint` : undefined}
        className="mt-0.5"
      />
      <div className="min-w-0">
        <div className="flex items-center gap-1.5">
          <label htmlFor={boxId} className="cursor-pointer text-sm font-medium text-secondary">{label}</label>
          {help}
        </div>
        {hint && <p id={`${boxId}-hint`} className="mt-0.5 text-xs text-subtle">{hint}</p>}
      </div>
    </div>
  );
}
