import type { CardProps } from "./dist/Components"

const minimal: CardProps = { title: "Home" }
const full: CardProps = { title: "Home", size: "compact", iconSrc: "home.png" }

// @ts-expect-error Missing required title
const missing: CardProps = { size: "regular" }
// @ts-expect-error Unsupported size
const invalid: CardProps = { title: "Home", size: "giant" }
// @ts-expect-error React uses iconSrc
const unmapped: CardProps = { title: "Home", icon: "home.png" }
