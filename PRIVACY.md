# Privacy policy

[Deutsch](DATENSCHUTZ.md)

This policy covers the add-on “Phone” (German: “Telefon”) for Betterbird and Thunderbird and its helper program `telefon-helfer.exe`. Last updated 29 December 2026, version 0.3.0.

**In short:** The phone only talks to your Fritz!Box. The developer receives no data. There are no statistics, no ads and no server of our own.

## What the add-on reads

- **Address books:** names, companies, phone numbers and email addresses, to show contacts and to put a name to callers.
- **Displayed message:** only the sender's address, and only when you click *Call* in the message. The add-on uses it to look up the phone number in the address book. It does not read the content of the message.
- **Selected text:** when you open the context menu, to see whether it is a phone number.

## What the add-on exchanges with the helper program

Add-ons cannot make calls themselves. A helper program therefore runs on the same computer. The mail program starts and stops it.

Sent to the helper program:

- the address of the Fritz!Box, the user name and, when you enter a new one, the password
- area code and country code, the chosen audio devices and sound settings
- the number you call and the name of that contact
- call controls: answer, hang up, mute, hold, keypad digits
- after an update, the new version of the helper program

Received from the helper program:

- the state of the sign-in and of the call
- a caller's number and name as provided by the Fritz!Box
- the names of microphones and speakers
- phone numbers from links you click outside the mail program, for example in the web browser
- whether the phone is the Windows default for phone numbers, and its own version number

The address book, emails and the call history are not sent to the helper program.

## What leaves the computer

- **To your Fritz!Box:** the user name, a proof of sign-in (the password itself is not transmitted), the dialled number, keypad digits and, during a call, the audio. Names from the address book are not sent to the box. As usual for IP phones on a Fritz!Box, this connection is not encrypted and is therefore meant for your home network only. The Fritz!Box and your phone provider process calls as with any other phone.
- **To GitHub:** Betterbird or Thunderbird checks there for new versions and downloads them. As with any request, GitHub sees your IP address. The [GitHub privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement) applies. You can turn this off under *Add-ons and Themes* in the automatic update settings.

The add-on does not record calls.

## What is stored

| What | Where | How to delete |
| --- | --- | --- |
| Settings, without the password | Mail program profile | Remove the add-on |
| Call history: the last 500 calls with number, name, time and duration | Mail program profile | *Clear call history* or remove the add-on |
| Password | Windows Credential Manager | *Remove account* |
| Which mail program was used last | Folder of the helper program | `installieren.ps1 -Uninstall` |

For incoming and missed calls the mail program shows a notification with the name or number. Windows may keep it in the notification centre.

## Questions

Please open an [issue on GitHub](https://github.com/HndrkDrs/thunderbird-telefon/issues) without including personal data. For confidential matters see [SECURITY.md](SECURITY.md). Changes to this policy are listed in the [file history](https://github.com/HndrkDrs/thunderbird-telefon/commits/main/PRIVACY.md).
