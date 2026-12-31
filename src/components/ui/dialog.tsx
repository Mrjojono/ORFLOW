import type { ComponentProps, ReactNode } from "react";
import { Dialog as DialogPrimitive } from "radix-ui";
import { cn } from "../../lib/utils";
import { CloseButton } from "./button";

interface DialogProps {
  open: boolean;
  /** Escape, the cross or a click outside. */
  onClose: () => void;
  title: ReactNode;
  description?: ReactNode;
  icon?: ReactNode;
  /** Buttons at the bottom, the main one last. */
  footer?: ReactNode;
  /** Set to false when a click outside would lose what the user typed. */
  closeOnOutsideClick?: boolean;
  className?: string;
  children: ReactNode;
}

export const dialogOverlay = "fixed inset-0 z-50 animate-fade bg-overlay";
export const dialogBox =
  "nokey fixed top-1/2 left-1/2 z-50 flex max-h-[85vh] w-[calc(100vw-2rem)] -translate-x-1/2 -translate-y-1/2 animate-fade flex-col overflow-hidden rounded-lg border border-border bg-surface shadow-float outline-none";

/** Every window of the app: title and cross on top, content that scrolls, buttons at the bottom. */
export function Dialog({ open, onClose, title, description, icon, footer, closeOnOutsideClick = true, className, children }: DialogProps) {
  return (
    <DialogPrimitive.Root open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className={dialogOverlay} />
        <DialogPrimitive.Content
          {...(description ? {} : { "aria-describedby": undefined })}
          onInteractOutside={(e) => {
            // Reading a notification does not close the window below it
            if (!closeOnOutsideClick || (e.target as Element | null)?.closest?.("[data-toasts]")) e.preventDefault();
          }}
          className={cn(dialogBox, "max-w-lg", className)}
        >
          <div className="flex items-start gap-3 border-b border-border py-4 pr-12 pl-5">
            {icon && <div className="flex size-8 shrink-0 items-center justify-center rounded-md border border-border bg-hover text-muted [&_svg]:size-4">{icon}</div>}
            <div className="min-w-0 flex-1">
              <DialogPrimitive.Title className="text-sm font-semibold text-foreground">{title}</DialogPrimitive.Title>
              {description && <DialogPrimitive.Description className="mt-0.5 text-xs text-subtle">{description}</DialogPrimitive.Description>}
            </div>
          </div>
          {children}
          {footer && <DialogFooter>{footer}</DialogFooter>}
          {/* Last, so that the focus starts on the content */}
          <DialogPrimitive.Close asChild>
            <CloseButton className="absolute top-3 right-3" />
          </DialogPrimitive.Close>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}

export function DialogBody({ className, ...props }: ComponentProps<"div">) {
  return <div className={cn("min-h-0 flex-1 overflow-y-auto px-5 py-4", className)} {...props} />;
}

export function DialogFooter({ className, ...props }: ComponentProps<"div">) {
  return <div className={cn("flex shrink-0 items-center justify-end gap-2 border-t border-border px-5 py-3", className)} {...props} />;
}
