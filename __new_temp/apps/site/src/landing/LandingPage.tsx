import { useState } from "react";
import { Hero } from "./Hero.tsx";
import { Fly } from "./Fly.tsx";
import { Find } from "./Find.tsx";
import { Showcase } from "./Showcase.tsx";
import { Spaces } from "./Spaces.tsx";
import { Try } from "./Try.tsx";
import { Private } from "./Private.tsx";
import { Faq } from "./Faq.tsx";
import { Encore } from "./Encore.tsx";
import { PRINTS, type Print } from "./keepsakes.ts";
import { pixelPage } from "./pixelPage.ts";

export function LandingPage() {
  const [print, remember] = useState(PRINTS[0]);
  const [request, setRequest] = useState<{ print: Print } | null>(null);
  const find = (item: Print) => {
    const field = document.querySelector<HTMLElement>("[data-find-bar]");
    if (!field) return;
    pixelPage(() => {
      if (!field.isConnected) return;
      remember(item);
      setRequest({ print: item });
      const offset = Math.max(86, (window.innerHeight - 530) / 2);
      window.scrollTo({
        top: field.getBoundingClientRect().top + window.scrollY - offset,
        behavior: "instant",
      });
    });
  };
  return (
    <main id="main" tabIndex={-1}>
      <Hero print={print} remember={remember} find={find} />
      <Fly />
      <Find lead={print.query} request={request} remember={remember} />
      <Showcase />
      <Spaces intoDark />
      <Try />
      <Private />
      <Faq />
      <Encore print={print} replay={() => find(print)} />
    </main>
  );
}
