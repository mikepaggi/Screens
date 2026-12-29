func example() {
    _ = ProfileCardProps(title: "Home")
    _ = ProfileCardProps(imageName: "home.png", size: .compact, title: "Home")
    #if MISSING_TITLE
    _ = ProfileCardProps(size: .regular)
    #endif
    #if INVALID_SIZE
    _ = ProfileCardProps(size: .giant, title: "Home")
    #endif
}
