import type { ComponentProps } from "react";
import { cva, type VariantProps } from "class-variance-authority";
import { X } from "lucide-react";
import { cn } from "../../lib/utils";

const buttonVariants = cva(
  "inline-flex shrink-0 items-center justify-center rounded-md border border-transparent font-medium whitespace-nowrap transition-colors duration-100 disabled:cursor-not-allowed disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        /** The main action. At most one per screen. */
        primary: "bg-primary text-primary-foreground hover:enabled:bg-primary-hover",
        secondary: "border-border bg-hover text-foreground hover:enabled:bg-active",
        outline: "border-border text-secondary hover:enabled:border-border-strong hover:enabled:bg-hover hover:enabled:text-foreground",
        ghost: "text-muted hover:enabled:bg-hover hover:enabled:text-foreground aria-pressed:bg-hover aria-pressed:text-foreground",
        /** Leads to a loss, but still asks or can be undone. */
        danger: "border-border text-danger hover:enabled:border-danger hover:enabled:bg-hover",
        /** The loss itself, in a confirmation. */
        destructive: "bg-danger-solid text-primary-foreground hover:enabled:bg-danger-solid-hover",
      },
      size: {
        xs: "h-6 gap-1 px-2 text-2xs [&_svg]:size-3",
        sm: "h-7 gap-1.5 px-2.5 text-xs [&_svg]:size-3.5",
        md: "h-8 gap-1.5 px-3 text-sm [&_svg]:size-4",
        "icon-xs": "size-6 [&_svg]:size-3.5",
        "icon-sm": "size-7 [&_svg]:size-4",
        icon: "size-8 [&_svg]:size-4",
      },
    },
    defaultVariants: { variant: "secondary", size: "md" },
  },
);

export type ButtonProps = ComponentProps<"button"> & VariantProps<typeof buttonVariants>;

export function Button({ className, variant, size, ...props }: ButtonProps) {
  return <button className={cn(buttonVariants({ variant, size }), className)} {...props} />;
}

/** A link that looks like a button. */
export function ButtonLink({ className, variant, size, ...props }: ComponentProps<"a"> & VariantProps<typeof buttonVariants>) {
  // `enabled` only exists for form controls
  const classes = buttonVariants({ variant, size }).replaceAll("hover:enabled:", "hover:");
  return <a className={cn(classes, className)} {...props} />;
}

/** The same cross everywhere: panel, windows, notifications. */
export function CloseButton({ size = "icon-sm", ...props }: Omit<ButtonProps, "children">) {
  return (
    <Button type="button" variant="ghost" size={size} aria-label="Close" {...props}>
      <X />
    </Button>
  );
}
