import DOMPurify from "dompurify";
import { marked } from "marked";

/**
 * Markdown to HTML that is safe to display. The text can come from a project written by
 * someone else: nothing in it may run, load a page, or draw outside its frame.
 */
export function renderMarkdown(text: string): string {
  return DOMPurify.sanitize(marked.parse(text, { async: false }), {
    USE_PROFILES: { html: true },
    FORBID_TAGS: ["style", "form", "input", "button", "textarea", "select", "img", "video", "audio", "source", "picture"],
    FORBID_ATTR: ["style", "class", "id", "href", "target"],
  });
}
