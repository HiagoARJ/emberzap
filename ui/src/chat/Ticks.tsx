import { IconStatusDelivered, IconStatusFailed, IconStatusPending, IconStatusRead, IconStatusSent } from "@/icons";
import type { MessageStatus } from "@/lib/types";
import { STATUS_LABEL } from "./labels";

export function Ticks({ status, size = 16 }: { status: MessageStatus; size?: number }) {
  const label = STATUS_LABEL[status];
  switch (status) {
    case "pending":
      return <IconStatusPending size={size - 2} className="fz-tick" aria-label={label} role="img" />;
    case "sent":
      return <IconStatusSent size={size} className="fz-tick" aria-label={label} role="img" />;
    case "delivered":
      return <IconStatusDelivered size={size} className="fz-tick" aria-label={label} role="img" />;
    case "read":
    case "played":
      return <IconStatusRead size={size} className="fz-tick is-read" aria-label={label} role="img" />;
    case "failed":
      return <IconStatusFailed size={size - 2} className="fz-tick is-failed" aria-label={label} role="img" />;
  }
}
