// Writes down each new phrase VoiceOver says, with the time, for `test-ui.sh
// speech`: osascript -l JavaScript speech.js FILE. Runs until it is stopped.
// Needs "Allow VoiceOver to be controlled with AppleScript" in VoiceOver Utility.
ObjC.import('Foundation')

function run(argv) {
  const voiceOver = Application('VoiceOver')
  $.NSFileManager.defaultManager.createFileAtPathContentsAttributes(argv[0], $(), $())
  const file = $.NSFileHandle.fileHandleForWritingAtPath(argv[0])
  // What the tests ask of VoiceOver's own cursor: a number, so that the same
  // move can be asked twice, and "right", "into item" or such.
  const asked = argv[0] + '.move'
  let last = null, done = ''
  while (true) {
    const move = ObjC.unwrap($.NSString.stringWithContentsOfFileEncodingError(asked, $.NSUTF8StringEncoding, null)) || ''
    if (move !== done) {
      done = move
      // JavaScript can't give this command its direction.
      const problem = Ref()
      $.NSAppleScript.alloc.initWithSource(`tell application "VoiceOver" to tell vo cursor to move ${move.slice(move.indexOf(' ') + 1)}`)
        .executeAndReturnError(problem)
      if (problem[0] && !problem[0].isNil()) console.log(`${move}: ${ObjC.unwrap(problem[0].description)}`)
    }
    const phrase = String(voiceOver.lastPhrase.content()).replace(/\s+/g, ' ').trim()
    if (phrase !== last) {
      file.writeData($(`${Date.now() / 1000}\t${phrase}\n`).dataUsingEncoding($.NSUTF8StringEncoding))
      last = phrase
    }
    delay(0.04)
  }
}
