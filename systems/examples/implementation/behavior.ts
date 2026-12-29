import { Card } from "./Card"

// Application-owned runtime test for behavior the API comparison cannot see.
if (Card({}) !== "regular") throw Error("An omitted size must default to regular")
if (Card({ size: "compact", iconSrc: "home.svg" }) !== "compact home.svg") {
  throw Error("Card must use the supplied size and icon")
}
