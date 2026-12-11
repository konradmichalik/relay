# Template for Casks/relay-app.rb in konradmichalik/homebrew-tap (D14). Fill version and sha256
# from the SHA256SUMS of the `app-v<version>` release.
cask "relay-app" do
  version "0.1.0"
  sha256 "REPLACE_WITH_DMG_SHA256"

  url "https://github.com/konradmichalik/relay/releases/download/app-v#{version}/relay_#{version}_universal.dmg"
  name "relay"
  desc "Client for .http files in the JetBrains HTTP Client dialect"
  homepage "https://github.com/konradmichalik/relay"

  # The CLI comes from the formula; the cask never links the CLI bundled in the app.
  depends_on formula: "konradmichalik/tap/relay"
  depends_on macos: :ventura

  app "relay.app"

  # The app is not signed or notarised; without this macOS blocks the first launch.
  postflight do
    system_command "/usr/bin/xattr",
                   args: ["-cr", "#{appdir}/relay.app"]
  end

  zap trash: [
    "~/Library/Application Support/io.github.konradmichalik.relay",
    "~/Library/Caches/io.github.konradmichalik.relay",
    "~/Library/WebKit/io.github.konradmichalik.relay",
  ]
end
