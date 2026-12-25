/**
 * The source of the Luminous feedback form (issue #3295). Run `setup` to create
 * the form; run it again after editing this file to update the same form, so
 * the public link and the prefill field ids never change. See README.md.
 *
 * Script Properties (Project Settings), never the repository, hold:
 *   FORM_ID      set by `setup`
 *   ALERT_EMAIL  optional; defaults to the running account plus "+luminous"
 */

const TITLE = "Luminous feedback";

const DESCRIPTION =
  "Hi, I'm Eric and I make the Luminous Music Player. Tell me what you " +
  "think: a bug, an idea, a question or something you like. No account " +
  "needed, and you can write in any language.\n\n" +
  "Privacy: your answers are stored by Google and read by me. Email is " +
  "optional and only used so I can reply to you. Please don't include " +
  "passwords or other private information. " +
  "Privacy policy: https://github.com/esoltys/luminous/blob/main/PRIVACY.md";

/** In form order. `key` names the stored item id, so never rename one. */
const QUESTIONS = [
  {
    key: "kind",
    type: "choice",
    title: "What kind of feedback is it?",
    choices: ["A problem", "An idea", "A question", "Something I like"],
    required: true,
  },
  {
    key: "message",
    type: "paragraph",
    title: "What would you like to tell me?",
    required: true,
  },
  {
    key: "email",
    type: "email",
    title: "Your email, if you'd like me to reply (optional)",
  },
  {
    key: "source",
    type: "text",
    title: "App version and system (optional)",
    help:
      "If you came from the app, website or user guide, this is filled in " +
      "for you. You can change or clear it.",
  },
];

/** Creates or updates the form, then logs the links the app and website need. */
function setup() {
  const form = openOrCreateForm_();
  form
    .setTitle(TITLE)
    .setDescription(DESCRIPTION)
    .setConfirmationMessage("Thank you! I'll read your feedback.")
    .setCollectEmail(false)
    .setLimitOneResponsePerUser(false)
    .setAllowResponseEdits(false)
    .setPublishingSummary(false);

  QUESTIONS.forEach((question, index) => {
    const item = applyQuestion_(form, question);
    form.moveItem(item.getIndex(), index);
  });

  installTrigger_(form);
  publishOnce_(form);
  logLinks_(form);
}

/** Sends a sample alert, to check the address and your mail filter. */
function sendTestAlert() {
  sendAlert_({ kind: "A question", message: "This is a test alert." }, "");
}

/** Trigger handler: emails one alert for each response. */
function onFeedbackSubmitted(event) {
  const answers = {};
  event.response.getItemResponses().forEach((itemResponse) => {
    const id = String(itemResponse.getItem().getId());
    const question = QUESTIONS.find((q) => storedItemId_(q.key) === id);
    if (question) answers[question.key] = itemResponse.getResponse();
  });
  sendAlert_(answers, event.source.getEditUrl());
}

function sendAlert_(answers, editUrl) {
  const lines = QUESTIONS.map((q) => `${q.title}\n${answers[q.key] || "-"}`);
  if (editUrl) lines.push(`All responses: ${editUrl}#responses`);
  const message = {
    to: alertEmail_(),
    name: TITLE,
    subject: `${TITLE}: ${answers.kind || "new response"}`,
    body: lines.join("\n\n"),
  };
  if (answers.email) message.replyTo = answers.email;
  MailApp.sendEmail(message);
}

function alertEmail_() {
  const configured = PropertiesService.getScriptProperties().getProperty("ALERT_EMAIL");
  return configured || Session.getEffectiveUser().getEmail().replace("@", "+luminous@");
}

/**
 * A stored id that no longer opens is an error rather than a reason to make a
 * second form, which would silently break every published link.
 */
function openOrCreateForm_() {
  const properties = PropertiesService.getScriptProperties();
  const id = properties.getProperty("FORM_ID");
  if (id) return FormApp.openById(id);
  const form = FormApp.create(TITLE, false);
  properties.setProperty("FORM_ID", form.getId());
  return form;
}

function storedItemId_(key) {
  return PropertiesService.getScriptProperties().getProperty(`ITEM_${key}`);
}

/** The Forms calls that add each kind of question and give back its type. */
const ITEM_TYPES = {
  choice: { add: "addMultipleChoiceItem", as: "asMultipleChoiceItem" },
  paragraph: { add: "addParagraphTextItem", as: "asParagraphTextItem" },
  email: { add: "addTextItem", as: "asTextItem" },
  text: { add: "addTextItem", as: "asTextItem" },
};

/** The question's item in the form, or null if the form has none yet. */
function findItem_(form, question) {
  const id = storedItemId_(question.key);
  const item = id ? form.getItemById(Number(id)) : null;
  return item ? item[ITEM_TYPES[question.type].as]() : null;
}

/** Updates the question's item in place, adding it if the form lacks it. */
function applyQuestion_(form, question) {
  let item = findItem_(form, question);
  if (!item) {
    item = form[ITEM_TYPES[question.type].add]();
    PropertiesService.getScriptProperties().setProperty(
      `ITEM_${question.key}`,
      String(item.getId()),
    );
  }
  item
    .setTitle(question.title)
    .setHelpText(question.help || "")
    .setRequired(Boolean(question.required));
  if (question.choices) item.setChoiceValues(question.choices);
  if (question.type === "email") {
    item.setValidation(
      FormApp.createTextValidation()
        .setHelpText("Enter an email address, or leave this empty.")
        .requireTextIsEmail()
        .build(),
    );
  }
  return findItem_(form, question);
}

function installTrigger_(form) {
  const installed = ScriptApp.getProjectTriggers().some(
    (t) => t.getHandlerFunction() === "onFeedbackSubmitted",
  );
  if (installed) return;
  ScriptApp.newTrigger("onFeedbackSubmitted").forForm(form).onFormSubmit().create();
}

/** Only the first time, so a rerun doesn't reopen a form you closed. */
function publishOnce_(form) {
  const properties = PropertiesService.getScriptProperties();
  if (properties.getProperty("PUBLISHED")) return;
  if (form.supportsAdvancedResponderPermissions()) form.setPublished(true);
  form.setAcceptingResponses(true);
  properties.setProperty("PUBLISHED", "true");
}

function logLinks_(form) {
  Logger.log(`Public link: ${form.getPublishedUrl()}`);
  Logger.log(`Edit link: ${form.getEditUrl()}`);
  ["kind", "source"].forEach((key) => {
    const question = QUESTIONS.find((q) => q.key === key);
    const item = findItem_(form, question);
    const sample = question.choices ? question.choices[0] : "SAMPLE";
    const url = form
      .createResponse()
      .withItemResponse(item.createResponse(sample))
      .toPrefilledUrl();
    Logger.log(`Prefill field for "${key}": ${url.match(/entry\.\d+/)[0]}`);
  });
}
