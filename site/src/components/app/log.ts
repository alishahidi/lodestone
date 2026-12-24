/** One line of the log of a session. */
export interface LogLine {
  time: string;
  what: string;
  text: string;
  by?: "you" | "agent";
  /** The line belongs to this answer to the question of the task. */
  after?: "yes" | "no";
}
