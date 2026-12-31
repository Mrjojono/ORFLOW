// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { renderMarkdown } from "./markdown";

describe("markdown of a project", () => {
  it("keeps its formatting", () => {
    const html = renderMarkdown("# Title\n\n**bold** `code` [link](https://example.com)\n\n- item");
    expect(html).toContain("<h1>Title</h1>");
    expect(html).toContain("<strong>bold</strong> <code>code</code>");
    expect(html).toContain("<li>item</li>");
    expect(html).toContain("link");
  });

  it.each([
    "<script>x()</script>",
    "<img src=x onerror=x()>",
    "<svg onload=x()></svg>",
    "[a](javascript:x())",
    "<a href='https://example.com' target=_blank onclick=x()>a</a>",
    "<iframe src='https://example.com'></iframe>",
    "<form action='https://example.com'><input name=a></form>",
    "<div style='position:fixed;inset:0'>a</div>",
    "<style>* { display: none }</style>",
    "![](https://example.com/seen.png)",
  ])("removes what is active in %s", (text) => {
    const page = document.createElement("div");
    page.innerHTML = renderMarkdown(text);
    expect(page.querySelector("script, img, svg, iframe, form, input, style")).toBeNull();
    const attributes = [...page.querySelectorAll("*")].flatMap((e) => e.getAttributeNames());
    expect(attributes).toEqual([]);
  });
});
