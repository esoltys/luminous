# Feedback form

The Google Form for people who have no GitHub account. `Code.gs` is its source: edit it here, paste it into the Apps Script project and run `setup` again. Edits made in the Forms editor to the title, description or questions are overwritten by the next run.

## First run

1. Go to <https://script.google.com>, choose **New project** and name it "Luminous feedback form".
2. Open **Project Settings** (gear icon) and turn on **Show "appsscript.json" manifest file in editor**.
3. In the **Editor**, replace the contents of `appsscript.json` and `Code.gs` with the files in this folder, and save.
4. Choose `setup` in the function list at the top and click **Run**. Google asks you to authorize the script (see below). Because the script is yours and unverified, you may have to click **Advanced** and then **Go to Luminous feedback form**. Approve every permission.
5. The log shows the public link, the edit link and two prefill field ids.
6. Open the edit link, click **Published** (top right), and check that responders are **Anyone with the link**. The script doesn't set this, because doing so would need access to all of your Drive.
7. Open the public link in a private window, where you are signed out, and send a test response.
8. Check that the alert arrived and that your mail filter caught it.

## Permissions

| Scope | What it lets the script do |
| --- | --- |
| `forms` | View, create, change and delete any form in your Google account, including its responses. |
| `script.scriptapp` | Manage this project's triggers, so it can run when a response arrives. |
| `script.send_mail` | Send email as you. It cannot read your mail. |
| `userinfo.email` | See your account's email address, to build the alert address. |

## Alert address

Alerts go to the address of the account running the script with `+luminous` before the `@`. To use another address, add a script property `ALERT_EMAIL` under **Project Settings > Script Properties**. Run `sendTestAlert` to try it.

## Script properties

`setup` stores `FORM_ID`, `ITEM_*` and `PUBLISHED` there. Don't delete them: without them the next run makes a new form, and every published link still points to the old one.

`setup` publishes the form only the first time. If you close the form in the Forms editor, a later run leaves it closed.
