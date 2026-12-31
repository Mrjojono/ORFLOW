import type { ComponentProps } from "react";
import { DropdownMenu as MenuPrimitive, Popover as PopoverPrimitive } from "radix-ui";
import { cn } from "../../lib/utils";

const floating = "nokey z-[60] animate-enter rounded-lg border border-border bg-elevated shadow-float outline-none";

/** One line of a menu, also used by the buttons of a popover. */
export const menuItemStyles =
  "flex h-8 w-full cursor-pointer items-center gap-2 rounded-md px-2 text-left text-sm text-secondary outline-none select-none hover:bg-hover hover:text-foreground focus-visible:bg-hover focus-visible:text-foreground data-[highlighted]:bg-hover data-[highlighted]:text-foreground [&_svg]:size-4 [&_svg]:shrink-0 [&_svg]:text-subtle";

/** Not modal: what is behind stays usable, a click there closes the menu. */
export function Menu(props: ComponentProps<typeof MenuPrimitive.Root>) {
  return <MenuPrimitive.Root modal={false} {...props} />;
}
export const MenuTrigger = MenuPrimitive.Trigger;

export function MenuContent({ className, ...props }: ComponentProps<typeof MenuPrimitive.Content>) {
  return (
    <MenuPrimitive.Portal>
      <MenuPrimitive.Content
        align="start"
        sideOffset={4}
        collisionPadding={8}
        className={cn(floating, "max-h-(--radix-dropdown-menu-content-available-height) overflow-y-auto p-1", className)}
        {...props}
      />
    </MenuPrimitive.Portal>
  );
}

export function MenuItem({ className, ...props }: ComponentProps<typeof MenuPrimitive.Item>) {
  return <MenuPrimitive.Item className={cn(menuItemStyles, className)} {...props} />;
}

export function MenuLabel({ className, ...props }: ComponentProps<typeof MenuPrimitive.Label>) {
  return <MenuPrimitive.Label className={cn("px-2 pt-2 pb-1 text-2xs font-medium text-subtle", className)} {...props} />;
}

export function MenuSeparator() {
  return <MenuPrimitive.Separator className="-mx-1 my-1 h-px bg-border-subtle" />;
}

export const Popover = PopoverPrimitive.Root;
export const PopoverTrigger = PopoverPrimitive.Trigger;

/** For what a menu cannot hold: a form, a line with several buttons. */
export function PopoverContent({ className, ...props }: ComponentProps<typeof PopoverPrimitive.Content>) {
  return (
    <PopoverPrimitive.Portal>
      <PopoverPrimitive.Content
        sideOffset={4}
        collisionPadding={8}
        className={cn(floating, "max-h-(--radix-popover-content-available-height) overflow-y-auto", className)}
        {...props}
      />
    </PopoverPrimitive.Portal>
  );
}
