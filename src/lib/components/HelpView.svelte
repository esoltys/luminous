<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import { walkthroughStore } from "../stores/walkthrough.svelte";
  import {
    ArrowUpRightIcon as ArrowUpRight,
    BookOpenIcon as BookOpen,
    BugIcon as Bug,
    ChatTeardropTextIcon as Feedback,
    CompassIcon as Compass,
    GithubLogoIcon as Github,
    HouseIcon as Home,
    RedditLogoIcon as Reddit,
    WifiSlashIcon as WifiSlash,
  } from "phosphor-svelte";
  import { GET_HELP_URL, GITHUB_REPO_URL, HOMEPAGE_URL } from "../utils/supportLinks";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import { openGuide } from "../utils/openGuide";
  import { reportProblem } from "../utils/reportProblem";
  import { sendFeedback } from "../utils/sendFeedback";

  let online = $state(true);

  const cards = [
    {
      id: "guide",
      title: "help.guideTitle",
      description: "help.guideDesc",
      icon: BookOpen,
      leavesApp: true,
      activate: () => openGuide(),
    },
    {
      id: "walkthrough",
      title: "help.walkthroughTitle",
      description: "help.walkthroughDesc",
      icon: Compass,
      leavesApp: false,
      activate: () => walkthroughStore.start(),
    },
    {
      id: "homepage",
      title: "settings.aboutHomepage",
      description: "help.homepageDesc",
      icon: Home,
      leavesApp: true,
      activate: () => openExternalUrl(HOMEPAGE_URL),
    },
    {
      id: "reddit",
      title: "settings.aboutDiscussions",
      description: "help.redditDesc",
      icon: Reddit,
      leavesApp: true,
      activate: () => openExternalUrl(GET_HELP_URL),
    },
    {
      id: "github",
      title: "settings.aboutGitHubRepo",
      description: "help.githubDesc",
      icon: Github,
      leavesApp: true,
      activate: () => openExternalUrl(GITHUB_REPO_URL),
    },
    {
      id: "report",
      title: "help.reportTitle",
      description: "help.reportDesc",
      icon: Bug,
      leavesApp: true,
      activate: reportProblem,
    },
    {
      id: "feedback",
      title: "help.feedbackTitle",
      description: "help.feedbackDesc",
      icon: Feedback,
      leavesApp: true,
      activate: sendFeedback,
    },
  ] as const;
</script>

<svelte:window bind:online />

<div class="@container h-full overflow-y-auto bg-brand-main">
  <div class="mx-auto max-w-3xl p-4 pb-dock @md:p-8 @md:pb-dock">
    <h1 class="text-2xl font-bold text-brand-text-primary">{i18n.t("sidebar.help")}</h1>
    <!-- Always present, so screen readers announce the text when it appears. -->
    <div role="status">
      {#if !online}
        <p class="mt-3 flex items-start gap-2 text-sm text-brand-text-primary">
          <WifiSlash class="w-4 h-4 shrink-0 translate-y-0.5" />
          <span class="min-w-0">{i18n.t("help.offline")}</span>
        </p>
      {/if}
    </div>
    <ul class="mt-6 grid grid-cols-1 gap-4 @xl:grid-cols-2">
      {#each cards as card (card.id)}
        <li class="flex min-w-0">
          <button
            type="button"
            onclick={card.activate}
            class="group flex w-full min-w-0 items-start gap-4 rounded-2xl border border-brand-border bg-brand-sidebar p-5 @md:p-6 text-start transition-colors hover:border-brand-accent"
          >
            <span
              class="flex w-12 h-12 shrink-0 items-center justify-center rounded-xl border border-brand-border bg-brand-main text-brand-accent-text"
            >
              <card.icon class="w-6 h-6" />
            </span>
            <span class="min-w-0 flex-1 wrap-break-word">
              <span class="block text-lg font-bold text-brand-text-primary">
                {i18n.t(card.title)}
              </span>
              <span class="mt-1 block text-sm text-brand-text-secondary">
                {i18n.t(card.description)}
                {#if card.leavesApp}
                  <span class="sr-only">{i18n.t("help.opensInBrowser")}</span>
                {/if}
              </span>
            </span>
            {#if card.leavesApp}
              <ArrowUpRight
                class="w-4 h-4 shrink-0 text-brand-text-secondary group-hover:text-brand-accent-text rtl:-scale-x-100"
              />
            {/if}
          </button>
        </li>
      {/each}
    </ul>
  </div>
</div>
