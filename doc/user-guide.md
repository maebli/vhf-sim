# VHF-Sim user guide

## Make your first call

Click **Guide me through a call** above the radio. The exercise gives you a practice vessel with a programmed identity and two saved contacts. You are the vessel operator. The simulator plays Harbour, the coast station. Allow about two minutes.

1. **Open DSC mode.** The four round buttons between the display and the number pad are soft keys. Their labels change with the display. Follow the white line from **DSC** to the top round button and press it.

![The white line beside DSC leads to the top round button.](rd68-soft-keys.png)

2. **Prepare a call.** Press the second button beside **Call**. The display shows **Routine to** and the first saved destination.

3. **Select Harbour.** Press the second button again, now labelled **Dir**, until **Harbour** appears. The coast station assigns the working channel.

4. **Review and transmit.** Press the bottom button beside **Send**. Check the station name. When the display reads **Press E to send**, press **E** on the number pad. The display shows **Waiting for acknowledge**.

5. **Watch the channel.** The simulated coast station replies after a short pause. The display changes to **24**, the channel for the voice conversation in this exercise. Click **Finish** to return to your own session. **End tutorial** lets you leave early.

The gold ring shows the next control. Outside the tutorial, the same buttons operate your own vessel. The instructor can use the Shore station window to answer a local call or a second operator can answer over TCP.

## Receive a call from shore

1. Open **Communication → Shore station**. Under **Call the vessel**, select **Routine · Individual**, then click **Address this vessel**. Check that **Destination MMSI** shows your vessel’s nine digits. Choose **CH 72** as the working channel.

2. Click **Send from shore**, then **Incoming Routine call · Open radio** or **Return to radio**. The display shows **Incoming**, the sender’s MMSI, and **CH 72**.

3. Click the second gray button for **Stop** to silence the alarm. The call stays on screen. Click the top gray button for **Ack** to acknowledge the individual call. The radio sends an acknowledgement and tunes to **72**.

## Tune the radio by hand

**Select a channel.** On the idle radio, click **7**, **2**, then **E**. The display shows **72**. On a keyboard, type the digits and press **Enter**. Finish within three seconds of the last digit. Use **C** or **Escape** to clear an unfinished entry.

**Return to channel 16.** Click the red **16** button below the display. On another channel, **D/W** switches on dual watch. You will see the display alternate between that channel and 16. Click **D/W** again to stop.

**Adjust sound and power.** Drag the upper **VOL** knob up to increase volume or down to lower it. Turning it all the way down switches the radio off. Drag it up again to switch on. The lower **SQ** knob controls squelch. Raise it to quiet the simulated background noise.

**Adjust the display and transmitter.** The lamp button cycles through backlight levels. **1/25** switches simulated transmit power between 1 and 25 watts. The display shows **Lo** or **Hi**. Channels 15, 17, 75 and 76 use low power.

**Use the keyboard.** **F1** through **F4** operate the four gray buttons from top to bottom. Read their current labels each time. For example, **F1** opens **DSC** on the idle radio, **F2** selects **Call** in DSC mode, and **F4** selects **Send** on a prepared call. **Enter** confirms transmission on the review screen.

## Choose a destination and working channel

Press **DSC → Call** on the radio. **Type** cycles through call categories. Read the soft-key labels each time the screen changes.

**Routine · Individual.** Use **Dir** to select a saved destination, or enter the nine-digit destination on the keypad and press **E** to accept the number. For a vessel, press the channel soft key, enter an intership channel such as **72**, and press **E**. A coast destination starts with **00** and supplies the working channel in its reply. Press **Send**, check the destination, then press **E** to transmit.

**Group.** Set the same group MMSI on participating vessels in **File → Settings** before the exercise. For example, use **023200001**. Press **Type** until the display shows **Group call**. Select the channel, press **Send**, then **E**. A group call completes without an acknowledgement.

**Safety** and **Urgency** address all stations. The simulator uses channel 16 for urgency.

**Save a frequent destination.** Open **File → Directory**, enter a name and MMSI, and click **Save station**. Click **Call** beside that entry to open a call addressed to it. Press **Send**, review the call, and press **E**.

## Practice GPS loss and a distress alert

1. In **File → GPS**, select **Signal lost** and return to the radio. Dashes replace the coordinates below the faceplate. To enter a position yourself, choose **Manual fix**, enable **Position available**, and enter latitude and longitude in decimal degrees. Use negative values for south or west. **GPS simulator** restores the simulated fix.

2. For a single distress transmission, enable **Exam mode** in **File → Settings**. Return to the radio and click the black **DISTRESS** cover between the two knobs. The red **DIST** button appears.

3. Press the gray button beside **Nature** to cycle through designations. Hold the red **DIST** button for five seconds. Releasing early cancels the countdown. After transmission, the radio waits for acknowledgement.

4. Open **Communication → Shore station** and click **Acknowledge** on the distress call. Return to the radio to see **16**. To abandon a pending exercise before acknowledgement, press the gray button beside **Stop**. In normal mode, an unanswered distress alert repeats every five minutes.

## Practice with a second vessel

1. Start two copies of VHF-Sim. In **File → Settings**, give each a different vessel MMSI. For example, use **232123456** for A and **232123457** for B.

2. On A, open **Communication → Network** and click **Start hub**. For two copies on one computer, keep **127.0.0.1:9540** as the listen address and the connection address. For two computers on a LAN, enter A’s LAN IP and port in both address fields on A and in the connection field on B.

3. Click **Connect** on each vessel, including A. Return to each radio and check for **TCP online**. Starting the hub and connecting the vessel are separate actions.

4. On A, press **DSC → Call**, enter B’s MMSI and press **E**. Use the channel soft key to select **72**, then press **E**, **Send**, and **E**. On B, press the soft key beside **Ack**. Both radios tune to **72**. To resume a local shore exercise, click **Disconnect** on the vessel.

## If you get stuck

**The radio is blank.** Drag the **VOL** knob up until the display lights.

**Send is missing.** For an individual call, select a directory entry or enter all nine digits and press **E**. Read the bottom soft-key label again.

**The simulator asks for an MMSI.** Set **Vessel MMSI** under **File → Settings**. The guided practice vessel already has an MMSI. For your own local exercise, use **232123456**. Put the shore station’s number in **Destination MMSI** when making the call. If the vessel MMSI is locked, use the displayed number for this session.

**The radio is waiting for acknowledgement.** In the guided call, Harbour replies automatically. In a separate local session, the instructor plays the shore operator. Go to **Communication → Shore station** and click **Acknowledge**. If the shore page has no incoming call, check for **Local station** below the radio and compare the destination with the shore station’s MMSI. Press **Stop** on the waiting radio before trying again. In a two-vessel exercise, the receiving operator presses **Ack**.
