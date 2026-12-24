// Writes down each new phrase VoiceOver says, with the time, for `test-ui.sh
// speech`: osascript -l JavaScript speech.js FILE. Runs until it is stopped.
// Needs "Allow VoiceOver to be controlled with AppleScript" in VoiceOver Utility.
ObjC.import('Foundation')

function run(argv) {
  const voiceOver = Application('VoiceOver')
  $.NSFileManager.defaultManager.createFileAtPathContentsAttributes(argv[0], $(), $())
  const file = $.NSFileHandle.fileHandleForWritingAtPath(argv[0])
  let last = null
  while (true) {
    const phrase = String(voiceOver.lastPhrase.content()).replace(/\s+/g, ' ').trim()
    if (phrase !== last) {
      file.writeData($(`${Date.now() / 1000}\t${phrase}\n`).dataUsingEncoding($.NSUTF8StringEncoding))
      last = phrase
    }
    delay(0.04)
  }
}
