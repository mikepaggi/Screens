// Application code. This module does not import Systems declarations.
export interface Props {
  iconSrc?: string
  size?: "regular" | "compact"
}

export function Card({ iconSrc, size = "regular" }: Props) {
  return [size, iconSrc].filter(Boolean).join(" ")
}

// The only explicit size used by this application is regular.
export const summary = Card({ size: "regular" })
