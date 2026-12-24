import { facts, inWords, languageList } from "./facts";

/** What visitors ask, and the answers. */
export const visitorQuestions: readonly { question: string; answer: string }[] = [
  {
    question: "What does it cost?",
    answer:
      "Lodestone is free. The agents use your own Claude plan or account. Plans, checks and reviews use tokens too, so a job can use more than one simple session. You can set limits, and a small job can go without a plan, checks and a review.",
  },
  {
    question: "Why not use Claude Code alone?",
    answer:
      "For one small job that you watch yourself, Claude Code alone is enough. Lodestone helps when the work is bigger, runs longer or touches several projects.",
  },
  {
    question: "Does my code leave my computer?",
    answer:
      "Lodestone sends your code to nobody. Claude Code sends what it needs for its work to Anthropic, as it does without Lodestone.",
  },
  {
    question: "Can it break my project?",
    answer:
      "Tasks work in copies, and finished work comes into your folder without a commit. You can take it out again. A guard asks before risky commands or refuses them, and an agent in a task cannot push. The guard protects against accidents, but it is not a wall: a program of your project, such as its tests, can still do what any program on your computer can.",
  },
  {
    question: "How many tasks run at once?",
    answer: `Up to ${inWords(facts.tasksAtOnce.value)} in each project. You choose the number.`,
  },
  {
    question: "Does it work with my language?",
    answer: `It works with any git repository. It finds the usual build and test commands for ${languageList}. For everything else you write the commands yourself.`,
  },
  {
    question: "Can I use another AI, or Windows or macOS?",
    answer: "Not today. Lodestone works with Claude Code on Linux. Other AIs, Windows and macOS are planned.",
  },
];
