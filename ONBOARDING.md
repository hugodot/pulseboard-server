# Onboarding a shop

One page: what we do before a box ships, what the owner does, and what goes
on the card in the box.

The owner should open the box, enter their Wi-Fi password, and see their own
store's numbers. No app, no account, no codes.

## Our side, before a unit ships

Commands are run where the server runs (see DEPLOY.md), except step 2, which
is run at the bench with the device plugged in.

A device never registers itself. Step 2 is the only way one is added, and it
ties the unit to this shop from its first wake-up.

- [ ] **1. Add the shop.** Use the name it trades under, its own time zone
      and its currency.

      ```bash
      pulseboardserver shop add "Tidebreak Outfitters" \
          --timezone America/New_York --currency USD
      ```

      The name is printed on every screen's footer, so a box sent to the
      wrong shop is obvious. It is also how every command below says which
      shop it means, so no two shops can share one. Capitals do not matter
      when you type it. The time zone decides what "today" means.

- [ ] **2. Register each unit with the shop.** In the firmware project, once
      per device:

      ```bash
      export PULSEBOARD_ADMIN_TOKEN=...      # the server's admin token
      python3 tools/provision.py --port /dev/cu.usbmodem101 \
          --server https://api.pulseboard.example \
          --shop "Tidebreak Outfitters"
      ```

      It reads the device's ID, registers it for the shop on the server, and
      writes the firmware and the device's token. It refuses any firmware
      image that is not a release build. When it finishes, the device draws
      "Hello from Pulseboard" and switches off.

      Check the name it prints: `registered for Tidebreak Outfitters`.
      Nothing secret is left on the bench computer, and there is no file to
      import.

      *If the bench cannot reach the server,* register by hand and pass the
      token it prints, which is shown once:

      ```bash
      pulseboardserver device register AA:BB:CC:DD:EE:FF "Tidebreak Outfitters"
      python3 tools/provision.py --port /dev/cu.usbmodem101 \
          --server https://api.pulseboard.example --token <the token>
      ```

- [ ] **3. Check it is on the list.**

      ```bash
      pulseboardserver device list
      ```

      Each unit shows its ID, `registered`, and the shop. It says "last seen
      never" on `/admin` until the owner turns it on.

- [ ] **4. Look at the screens before boxing.**

      ```bash
      pulseboardserver render-previews --shop "Tidebreak Outfitters" --out previews
      ```

      Open `previews/contact_sheet.png`. Check the store name in the footer
      and that the numbers look like this shop's.

      *For now every shop shows example data, until the warehouse
      connection is built. Nothing on a screen says so: the footer names
      the shop either way. `/admin` and `status` say it.*

- [ ] **5. Make the settings link** and keep it for the welcome email:

      ```bash
      pulseboardserver settings-link "Tidebreak Outfitters"
      ```

- [ ] **6. Box it** with the card below, a USB-C cable, and the stand.

- [ ] **7. After it arrives,** check `/admin`. The unit should have checked in
      within a day of delivery. A unit silent for over 2 hours, or under 20%
      battery, is flagged there.

If a unit breaks, register a new one for the same shop (step 2), then:

```bash
pulseboardserver device swap <old device ID> <new device ID>
```

The new unit takes over where the old one was. The old one stops working.

To send a unit to a different shop, `pulseboardserver device assign <device
ID> <shop name>` moves it and keeps its token: nothing to do at the bench.
`device revoke <device ID>` stops a lost unit. It then shows "Needs our
help" and can only come back by being registered again. It stays on
`/admin`, marked "revoked", until it is registered again or taken off the
list with `device remove <device ID>`, which also deletes its check-in
history.

## The owner's side

Nothing is required beyond Wi-Fi. The settings link is optional. We send it
by email after the box arrives:

> Your Pulseboard is set up for Tidebreak Outfitters. If you want to change
> which screens it shows, or when it rests overnight, use this link. Keep it
> to yourself: anyone with the link can change your settings.
>
> https://api.pulseboard.example/s/…

On that page the owner can:

- choose which screens show, and in what order
- choose whether the display moves through them by itself (it does unless
  they switch it off) or stays on one screen
- set their handling time (after how many days a paid order counts as late)
- tick the Gorgias tags their team uses for "where is my order?" tickets
- set quiet hours, when the screen stops updating overnight
- set the limits past which a screen warns ("Over your limit of 10")
- see each screen as it looks right now

A change shows on the device at its next update, within about ten minutes.

If a link leaks, revoke it and send a new one:

```bash
pulseboardserver settings-link "Tidebreak Outfitters" --revoke
pulseboardserver settings-link "Tidebreak Outfitters"
```

## The card in the box

Print on one side of an A6 card.

> **Your Pulseboard**
>
> **In the box:** the Pulseboard, a stand, a USB-C cable.
>
> **To start**
> 1. Press the power button on the side.
> 2. On your phone, join the Wi-Fi network called **Pulseboard-XXXX**. A page
>    opens by itself.
> 3. Pick your shop's Wi-Fi and type its password.
>
> That's it. Your store's numbers appear within a minute.
>
> **Wi-Fi:** Pulseboard uses 2.4 GHz Wi-Fi. Most routers offer it under the
> same name as their faster network. If yours has a separate "5G" network,
> choose the other one.
>
> **Buttons**
> - **Bottom side button:** show the next screen now. After the last one it
>   starts again with the first. Hold for 3 seconds to switch off.
> - **Top side button:** go back one screen. It works for a minute after the
>   screen last changed. If nothing happens, press the bottom button first.
> - **OK:** fetch the latest numbers now. Hold for 5 seconds to change Wi-Fi.
>
> Left alone, it moves to the next screen by itself about every ten
> minutes.
>
> **"Updated" time:** the bottom right corner shows when the numbers were
> last worked out. Pulseboard fetches fresh numbers about every fifty
> minutes during the day, and rests overnight to save the battery.
>
> **Battery:** a charge lasts about a month. Plug in the USB-C cable when the
> screen says "Please charge me". It works while charging.
>
> **Need a hand?** Write to **support@pulseboard.example** and tell us the
> name on the bottom left of the screen.
>
> **Not for you?** Send it back within 30 days for a full refund.

The support address is a placeholder, like the domain. The battery line is
our estimate: change it once the sleep current has been measured.
