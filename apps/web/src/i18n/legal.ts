/**
 * Privacy policy, terms of service and data deletion instructions (`/privacy`, `/terms`,
 * `/data-deletion`), in English and Roman Urdu. Kept out of `copy.ts` so only the legal pages load
 * this text. `{email}` is replaced with the support address (`NEXT_PUBLIC_SUPPORT_EMAIL`).
 *
 * NOTE FOR THE OWNER: this is a plain-language first draft written for the product as built. It is
 * not legal advice. Have a lawyer in Pakistan review it (consumer protection, the Prevention of
 * Electronic Crimes Act 2016, tax record keeping, and the upcoming personal data protection law)
 * before launch, and again whenever the product changes how it uses data. Update `LEGAL_UPDATED`
 * whenever the text changes.
 */

import type { Lang } from "@/lib/site";

/** When the legal texts last changed (ISO date). */
export const LEGAL_UPDATED = "2026-12-02";

export type LegalDocId = "privacy" | "terms" | "deletion";

/** One block of a section: a paragraph, a bulleted list or numbered steps. `{email}` becomes a mail link. */
export type LegalBlock = { p: string } | { list: string[] } | { steps: string[] };

export type LegalSection = { id: string; title: string; blocks: LegalBlock[] };

export type LegalDoc = {
  /** Metadata title (browser tab). */
  metaTitle: string;
  /** Page heading; `accent` is the one word set in the serif accent face. */
  title: string;
  accent: string;
  intro: string;
  sections: LegalSection[];
};

type LegalCopy = {
  updated: string;
  /** "2 December 2026" in this language. */
  updatedDate: string;
  onThisPage: string;
  docsNav: string;
  docNames: Record<LegalDocId, string>;
  contactTitle: string;
  contactBody: string;
  settingsCta: string;
  docs: Record<LegalDocId, LegalDoc>;
};

const en: LegalCopy = {
  updated: "Last updated",
  updatedDate: "2 December 2026",
  onThisPage: "On this page",
  docsNav: "Legal pages",
  docNames: { privacy: "Privacy", terms: "Terms", deletion: "Data deletion" },
  contactTitle: "Questions?",
  contactBody: "Write to {email}. A real person reads every message, usually within two working days.",
  settingsCta: "Open Settings",
  docs: {
    privacy: {
      metaTitle: "Privacy policy",
      title: "Your data,",
      accent: "plainly.",
      intro:
        "This page explains what CollabSeal collects, why, who else sees it, how long we keep it and what you can do about it. We wrote it in plain words on purpose.",
      sections: [
        {
          id: "who-we-are",
          title: "Who we are",
          blocks: [
            {
              p: "CollabSeal is an online marketplace in Pakistan that connects micro-creators (Instagram creators with roughly 2,000 to 50,000 followers) with brands for paid and barter collaborations. \"We\" and \"us\" mean CollabSeal. You can reach us at {email}.",
            },
          ],
        },
        {
          id: "what-we-collect",
          title: "What we collect",
          blocks: [
            { p: "Only what the marketplace needs to work:" },
            {
              list: [
                "Account details. Brands: work email, brand name and password (we store only a one-way scrambled version, never the password itself), plus the website, Instagram handle, city, industry and about text you choose to add. Creators: an email address, if you add one for notifications.",
                "Instagram data, for creators. When you tap \"Continue with Instagram\", Instagram asks for your permission first. With it we use the Instagram API with Instagram Login (the instagram_business_basic permission) to read your username, name, profile picture, bio, account type, follower, following and post counts, and your recent posts with their like and comment counts. We keep the access Instagram gives us, encrypted. We never see your Instagram password, never post for you and never read your messages.",
                "What you create on CollabSeal: your profile and rates, offers, deals, chat messages, post links you submit, reviews, reports and campaign applications.",
                "Payment records. When you buy Sparks or a pass we record the order: product, amount, payment method, status and the payment provider's reference. You pay on JazzCash's own pages, so we never see or store your card number, wallet PIN or bank details.",
                "Technical data. A sign-in cookie, your theme and language choice, short-lived server logs (time, page, errors) and privacy-friendly visit counts. We use no advertising trackers. Visitor counts use a code that changes every day, and we don't keep raw IP addresses for analytics; IP addresses are used briefly to stop abuse such as repeated sign-in attempts.",
              ],
            },
          ],
        },
        {
          id: "why",
          title: "Why we use it",
          blocks: [
            {
              list: [
                "To run the marketplace: show creator profiles and stats to brands, deliver offers, deals, chat, notifications and emails about your deals.",
                "To estimate a creator's Real-ness score from public engagement numbers. It is an estimate, never a verdict, and we always show what it is based on.",
                "To check that a post a creator submits for a deal really is on their Instagram account.",
                "To take payments for Sparks and passes, and keep the financial records the law requires.",
                "To keep CollabSeal safe: prevent fraud and abuse, look into reports, and enforce our terms.",
              ],
            },
            {
              p: "We use your data because you asked us to provide this service, to meet legal duties, and to protect our users. We don't sell personal data, and we don't send marketing emails without asking you first.",
            },
          ],
        },
        {
          id: "who-sees-it",
          title: "Who can see what",
          blocks: [
            {
              list: [
                "Brands on CollabSeal see a creator's public profile: username, stats, Real-ness score, recent posts and, once signed in, rates. A creator's media-kit page (collabseal.com/c/username) can be shared publicly.",
                "Creators see a brand's public profile: name, city, industry, links, its pays-on-time record and reviews.",
                "The other side of a deal sees that deal's details, messages and reviews.",
                "A small CollabSeal team can see account data to support you and to handle reports and disputes.",
              ],
            },
          ],
        },
        {
          id: "sharing",
          title: "Who we share it with",
          blocks: [
            { p: "Only with services that help us run CollabSeal, and only what each one needs:" },
            {
              list: [
                "Our payment provider (JazzCash) to process payments for Sparks and passes.",
                "Our email provider to deliver emails such as email verification, password reset and deal updates.",
                "Our hosting provider, whose servers run the website and store the database.",
                "Meta (Instagram), when you sign in with Instagram, under Meta's own terms.",
                "Authorities, when Pakistani law requires it.",
              ],
            },
          ],
        },
        {
          id: "retention",
          title: "How long we keep it",
          blocks: [
            {
              list: [
                "Your account data, for as long as your account is open.",
                "Instagram data is refreshed regularly while your account is open, and deleted when you delete your account.",
                "When you delete your account, we remove your personal details at once. Deals, messages and reviews stay visible to the people you worked with, shown as \"Deleted account\". Payment records are kept for as long as tax and accounting law requires.",
                "Server logs are deleted after 7 days, visit counts are kept only as totals, and database backups are replaced after 14 days.",
              ],
            },
          ],
        },
        {
          id: "your-rights",
          title: "Your choices and rights",
          blocks: [
            {
              list: [
                "See and fix your data: most of it is on your profile and settings pages, where you can edit it any time.",
                "Get a copy: write to {email} and we'll send what we hold about you.",
                "Delete your account and its data: Settings, then Delete account. The data deletion page explains what happens.",
                "Withdraw Instagram access: delete your CollabSeal account, or remove CollabSeal in the Instagram app under Settings, Apps and websites.",
              ],
            },
          ],
        },
        {
          id: "security",
          title: "How we protect it",
          blocks: [
            {
              p: "The site uses HTTPS everywhere. Passwords are stored only as one-way hashes, Instagram access is encrypted, sign-in attempts are limited, and only people who need it can reach the database. No system is perfectly secure, so if we ever find a breach that affects you, we'll tell you.",
            },
          ],
        },
        {
          id: "age",
          title: "Age",
          blocks: [{ p: "CollabSeal is for people who are at least 18 years old." }],
        },
        {
          id: "changes",
          title: "Changes to this policy",
          blocks: [
            {
              p: "When this policy changes we update this page and the date at the top. If a change matters for how we use your data, we'll tell you by email or in the app before it applies.",
            },
          ],
        },
      ],
    },
    terms: {
      metaTitle: "Terms of service",
      title: "The rules,",
      accent: "simply.",
      intro:
        "These terms are the agreement between you and CollabSeal when you use the website. By creating an account you accept them, so please read them. They are short on purpose.",
      sections: [
        {
          id: "who-can-use",
          title: "Who can use CollabSeal",
          blocks: [
            {
              list: [
                "You are at least 18 and able to make a binding agreement under Pakistani law.",
                "Brands are real businesses (or people acting for one) and give true details about it.",
                "Creators sign in with an Instagram Professional (Creator or Business) account that they own and control.",
                "One account per person or business. Keep your password safe; you are responsible for what happens in your account.",
              ],
            },
          ],
        },
        {
          id: "how-deals-work",
          title: "How deals work",
          blocks: [
            {
              p: "CollabSeal is a meeting place. Brands send offers, creators accept or decline, and the deal is between the brand and the creator. CollabSeal is not a party to it.",
            },
            {
              list: [
                "Brands pay creators directly. CollabSeal does not hold, collect or transfer deal money, and there is no escrow.",
                "We record each step, send reminders, and show each brand's pays-on-time record and reviews from both sides.",
                "If something goes wrong, either side can raise a dispute and our team may review it and close it as completed or cancelled. That decision is about the deal's status on CollabSeal; it does not decide a legal claim between you.",
                "Paid posts must follow the law and Instagram's rules, including clearly labelling them as paid partnerships.",
              ],
            },
          ],
        },
        {
          id: "sparks-and-passes",
          title: "Sparks and passes",
          blocks: [
            {
              list: [
                "Sparks are prepaid credits that brands use to send offers: 1 Spark per offer. They are not money, have no cash value, and can't be transferred, sold or withdrawn.",
                "Sparks are non-refundable, with the automatic refunds built into CollabSeal: your Spark comes back when a creator declines your offer, when you withdraw it before they answer, or when it expires unanswered after 72 hours.",
                "Brand Pass and Creator Pass unlock extra features for 30 days. They are non-refundable; buying one while it is active adds 30 days.",
                "Prices are in Pakistani rupees and shown before you pay. Payments are processed by JazzCash under its own terms.",
                "If you were charged but your Sparks or pass did not arrive, write to {email} with your payment reference and we'll put it right.",
              ],
            },
          ],
        },
        {
          id: "conduct",
          title: "What's not allowed",
          blocks: [
            {
              list: [
                "Buying followers, likes or comments, or misleading anyone about your reach or engagement.",
                "Not paying for work you approved, or not delivering work you accepted.",
                "Fraud, scams, fake identities or pretending to be someone else.",
                "Harassment, hate, threats, or sexual or violent content.",
                "Promoting illegal products or services.",
                "Spam, copying data off the site with bots, or trying to break or get around CollabSeal's security.",
              ],
            },
            {
              p: "You are responsible for what you post. You let us show your profile and content inside CollabSeal (and on your public media-kit page) for as long as your account is open.",
            },
          ],
        },
        {
          id: "instagram",
          title: "Instagram",
          blocks: [
            {
              p: "Creator stats come from Instagram with your permission and are subject to Meta's terms. We can't promise that Instagram's service is always available or accurate. The Real-ness score is our estimate from public numbers, not a statement of fact about anyone.",
            },
          ],
        },
        {
          id: "suspension",
          title: "Suspension and closing accounts",
          blocks: [
            {
              p: "We may suspend or close an account that breaks these terms or puts other users at risk, where needed without warning. A suspended account can't sign in and is hidden from others. You can delete your own account at any time in Settings, once your open deals are finished or closed. Unused Sparks are lost when an account is deleted or closed for breaking these terms.",
            },
          ],
        },
        {
          id: "liability",
          title: "Our responsibility",
          blocks: [
            {
              p: "We work hard to keep CollabSeal running and honest, but we provide it as it is. We can't guarantee that you will get deals, that every user tells the truth, or that the site is never down.",
            },
            {
              p: "As far as the law allows, CollabSeal is not responsible for what other users do or fail to do, including payments between brands and creators, or for indirect losses such as lost profit. Our total responsibility to you for any claim is limited to what you paid CollabSeal in the 12 months before it. Nothing here removes rights that Pakistani law gives you and that can't be removed.",
            },
          ],
        },
        {
          id: "changes",
          title: "Changes",
          blocks: [
            {
              p: "We may update these terms as CollabSeal grows. We'll update the date at the top and tell you about important changes before they apply. Using CollabSeal after that means you accept the new terms.",
            },
          ],
        },
        {
          id: "law",
          title: "Law and disputes",
          blocks: [
            {
              p: "These terms are governed by the laws of Pakistan, and the courts of Pakistan decide any dispute about them. Please write to {email} first: most problems are solved faster that way.",
            },
          ],
        },
      ],
    },
    deletion: {
      metaTitle: "Data deletion",
      title: "Delete your",
      accent: "data.",
      intro:
        "You can delete your CollabSeal account, and the data that comes with it, at any time. Here is how, and exactly what happens.",
      sections: [
        {
          id: "yourself",
          title: "Delete it yourself",
          blocks: [
            {
              steps: [
                "Sign in to CollabSeal.",
                "Open Settings and scroll to Delete account.",
                "Brands enter their password. Everyone types DELETE to confirm.",
                "You are signed out everywhere, and the deletion is done at once.",
              ],
            },
            {
              p: "Open deals (offers waiting for an answer, deals in progress, waiting for payment or in dispute) have to be finished or closed first, so nobody is left halfway through a deal.",
            },
          ],
        },
        {
          id: "what-is-deleted",
          title: "What we delete",
          blocks: [
            {
              list: [
                "Your email address and password, so the account can never be signed in to again.",
                "Your profile details: name, bio and rates for creators; brand name, website, Instagram handle and about text for brands.",
                "All Instagram data we stored: the access Instagram gave us, your profile information, your recent posts and your daily stats.",
                "Your notifications. A brand's open campaigns are closed.",
              ],
            },
          ],
        },
        {
          id: "what-stays",
          title: "What stays",
          blocks: [
            {
              list: [
                "Deals, chat messages and reviews you had with other people stay visible to them, shown as \"Deleted account\" or \"Deleted brand\", because they are part of their history too.",
                "Payment records for Sparks and passes, for as long as tax and accounting law requires.",
              ],
            },
            {
              p: "If you sign in with the same Instagram account later, you start over with a brand-new, empty account.",
            },
          ],
        },
        {
          id: "by-email",
          title: "Ask us by email",
          blocks: [
            {
              p: "Can't sign in? Write to {email} with the subject \"Delete my account\". Send it from the email address on your account, or, for creators, include your Instagram username. We'll confirm that the account is yours, delete it within 30 days (usually much sooner), and reply when it's done.",
            },
          ],
        },
        {
          id: "instagram",
          title: "Removing CollabSeal from Instagram",
          blocks: [
            {
              p: "In the Instagram app, go to Settings, then Apps and websites, and remove CollabSeal. That stops our access to your Instagram account straight away. To also delete the data we already stored, delete your CollabSeal account as described above, or email us.",
            },
          ],
        },
      ],
    },
  },
};

const ur: LegalCopy = {
  updated: "Aakhri update",
  updatedDate: "2 December 2026",
  onThisPage: "Is page par",
  docsNav: "Qanooni pages",
  docNames: { privacy: "Privacy", terms: "Terms", deletion: "Data deletion" },
  contactTitle: "Koi sawal?",
  contactBody: "{email} par likho. Har message ek asli insaan parhta hai, aam tor par do working days mein.",
  settingsCta: "Settings kholo",
  docs: {
    privacy: {
      metaTitle: "Privacy policy",
      title: "Aap ka data,",
      accent: "saaf saaf.",
      intro:
        "Yeh page batata hai ke CollabSeal kya data leta hai, kyun, aur kaun dekhta hai, kitni der rakhta hai aur aap kya kar sakte hain. Hum ne yeh jaan boojh kar aasaan alfaaz mein likha hai.",
      sections: [
        {
          id: "who-we-are",
          title: "Hum kaun hain",
          blocks: [
            {
              p: "CollabSeal Pakistan ka ek online marketplace hai jo micro-creators (taqreeban 2,000 se 50,000 followers wale Instagram creators) ko brands ke saath paid aur barter collabs ke liye milata hai. \"Hum\" ka matlab CollabSeal hai. Hum se {email} par raabta karo.",
            },
          ],
        },
        {
          id: "what-we-collect",
          title: "Hum kya data lete hain",
          blocks: [
            { p: "Sirf wohi jo marketplace chalane ke liye zaroori hai:" },
            {
              list: [
                "Account ki details. Brands: work email, brand ka naam aur password (hum sirf us ka ek-tarfa scrambled version rakhte hain, asli password kabhi nahi), aur website, Instagram handle, shehar, industry aur about agar aap add karo. Creators: email, agar notifications ke liye add karo.",
                "Instagram data, creators ka. Jab aap \"Continue with Instagram\" dabate ho, Instagram pehle aap se ijazat maangta hai. Us ijazat se hum Instagram API with Instagram Login (instagram_business_basic permission) ke zariye aap ka username, naam, profile picture, bio, account type, followers, following aur posts ki ginti, aur recent posts un ke likes aur comments ke saath parhte hain. Instagram jo access deta hai woh hum encrypt kar ke rakhte hain. Hum aap ka Instagram password kabhi nahi dekhte, aap ki taraf se post nahi karte aur aap ke messages nahi parhte.",
                "Jo aap CollabSeal par banate ho: profile aur rates, offers, deals, chat messages, deal ke liye post links, reviews, reports aur campaign applications.",
                "Payment ka record. Jab aap Sparks ya pass khareedte ho to hum order note karte hain: product, raqam, payment method, status aur payment provider ka reference. Payment JazzCash ke apne pages par hoti hai, is liye hum aap ka card number, wallet PIN ya bank details na dekhte hain na rakhte hain.",
                "Technical data. Sign-in cookie, theme aur zubaan ki pasand, thori der ke server logs (waqt, page, errors) aur privacy ka khayal rakhne wali visits ki ginti. Koi advertising tracker nahi. Visitors ki ginti ek aise code se hoti hai jo roz badalta hai, aur analytics ke liye hum asli IP address nahi rakhte; IP address sirf thori der ke liye abuse rokne mein use hota hai, jaise baar baar sign-in ki koshish.",
              ],
            },
          ],
        },
        {
          id: "why",
          title: "Hum yeh data kyun use karte hain",
          blocks: [
            {
              list: [
                "Marketplace chalane ke liye: brands ko creators ki profile aur stats dikhana, offers, deals, chat, notifications aur deals ki emails pohanchana.",
                "Public engagement ke numbers se creator ka Real-ness score andaza lagane ke liye. Yeh andaza hai, faisla nahi, aur hum hamesha dikhate hain kis buniyad par hai.",
                "Yeh check karne ke liye ke creator ne deal ke liye jo post di woh waqai us ke Instagram account par hai.",
                "Sparks aur passes ki payment lene aur qanoon ke mutabiq hisaab ka record rakhne ke liye.",
                "CollabSeal ko mehfooz rakhne ke liye: fraud aur abuse rokna, reports dekhna aur apni terms par amal karwana.",
              ],
            },
            {
              p: "Hum aap ka data is liye use karte hain ke aap ne yeh service maangi, qanooni zimmedariyan poori karni hain, aur users ki hifazat karni hai. Hum personal data bechte nahi, aur aap se pooche baghair marketing emails nahi bhejte.",
            },
          ],
        },
        {
          id: "who-sees-it",
          title: "Kaun kya dekh sakta hai",
          blocks: [
            {
              list: [
                "CollabSeal par brands creator ki public profile dekhte hain: username, stats, Real-ness score, recent posts aur, sign in hone ke baad, rates. Creator ka media-kit page (collabseal.com/c/username) public share ho sakta hai.",
                "Creators brand ki public profile dekhte hain: naam, shehar, industry, links, waqt par payment ka record aur reviews.",
                "Deal ki doosri party us deal ki details, messages aur reviews dekhti hai.",
                "CollabSeal ki ek chhoti team aap ki madad, reports aur disputes ke liye account data dekh sakti hai.",
              ],
            },
          ],
        },
        {
          id: "sharing",
          title: "Hum kis ke saath share karte hain",
          blocks: [
            { p: "Sirf un services ke saath jo CollabSeal chalane mein madad karti hain, aur har ek ko sirf utna jitna us ko chahiye:" },
            {
              list: [
                "Hamara payment provider (JazzCash), Sparks aur passes ki payment ke liye.",
                "Hamara email provider, email verification, password reset aur deal updates jaisi emails pohanchane ke liye.",
                "Hamara hosting provider, jis ke servers par website aur database chalte hain.",
                "Meta (Instagram), jab aap Instagram se sign in karte ho, Meta ki apni terms ke mutabiq.",
                "Hukoomati idaare, jab Pakistani qanoon is ka taqaza kare.",
              ],
            },
          ],
        },
        {
          id: "retention",
          title: "Hum kitni der rakhte hain",
          blocks: [
            {
              list: [
                "Account ka data, jab tak aap ka account khula hai.",
                "Instagram data account khula hone tak waqtan fawaqtan refresh hota hai, aur account delete karne par delete ho jata hai.",
                "Account delete karne par hum aap ki personal details foran hata dete hain. Deals, messages aur reviews un logon ko nazar aate rehte hain jin ke saath aap ne kaam kiya, \"Deleted account\" ke naam se. Payment ka record utni der rehta hai jitna tax aur accounting ka qanoon kehta hai.",
                "Server logs 7 din baad delete ho jate hain, visits ki ginti sirf totals ki soorat mein rehti hai, aur database backups 14 din baad naye backups se badal jate hain.",
              ],
            },
          ],
        },
        {
          id: "your-rights",
          title: "Aap ke ikhtiyaar aur haqooq",
          blocks: [
            {
              list: [
                "Apna data dekho aur theek karo: zyada tar aap ki profile aur settings pages par hai, jahan aap kabhi bhi edit kar sakte ho.",
                "Copy lo: {email} par likho, hum aap ke baare mein jo data hai woh bhej denge.",
                "Account aur us ka data delete karo: Settings, phir Delete account. Data deletion page batata hai kya hota hai.",
                "Instagram ka access wapas lo: apna CollabSeal account delete karo, ya Instagram app mein Settings, Apps and websites mein ja kar CollabSeal hata do.",
              ],
            },
          ],
        },
        {
          id: "security",
          title: "Hum data ki hifazat kaise karte hain",
          blocks: [
            {
              p: "Poori site HTTPS par chalti hai. Passwords sirf ek-tarfa hash ki soorat mein rakhe jate hain, Instagram ka access encrypted hai, sign-in ki koshishen mehdood hain, aur database tak sirf woh log pohanch sakte hain jinhein zaroorat hai. Koi system sau feesad mehfooz nahi hota, is liye agar kabhi aisi breach mili jo aap par asar kare, to hum aap ko batayenge.",
            },
          ],
        },
        {
          id: "age",
          title: "Umar",
          blocks: [{ p: "CollabSeal sirf 18 saal ya us se zyada umar ke logon ke liye hai." }],
        },
        {
          id: "changes",
          title: "Is policy mein tabdeeli",
          blocks: [
            {
              p: "Jab yeh policy badlegi to hum yeh page aur upar wali tareekh update karenge. Agar tabdeeli aap ke data ke istemaal par asar daale, to lagu hone se pehle hum email ya app mein bata denge.",
            },
          ],
        },
      ],
    },
    terms: {
      metaTitle: "Terms of service",
      title: "Rules,",
      accent: "seedhe saade.",
      intro:
        "Yeh terms aap aur CollabSeal ke darmiyan agreement hain jab aap website use karte ho. Account bana kar aap inhein maan lete ho, is liye zaroor parho. Yeh jaan boojh kar chhoti rakhi gayi hain.",
      sections: [
        {
          id: "who-can-use",
          title: "CollabSeal kaun use kar sakta hai",
          blocks: [
            {
              list: [
                "Aap ki umar kam az kam 18 saal hai aur aap Pakistani qanoon ke mutabiq pakka agreement kar sakte ho.",
                "Brands asli businesses hain (ya un ki taraf se kaam karne wale log) aur apne business ki sahi details dete hain.",
                "Creators Instagram ke Professional (Creator ya Business) account se sign in karte hain jo un ka apna hai aur un ke control mein hai.",
                "Har insaan ya business ka ek account. Apna password mehfooz rakho; aap ke account mein jo hota hai us ki zimmedari aap ki hai.",
              ],
            },
          ],
        },
        {
          id: "how-deals-work",
          title: "Deals kaise chalti hain",
          blocks: [
            {
              p: "CollabSeal milne ki jagah hai. Brands offers bhejte hain, creators accept ya decline karte hain, aur deal brand aur creator ke darmiyan hoti hai. CollabSeal us deal ka hissa nahi.",
            },
            {
              list: [
                "Brands creators ko seedha pay karte hain. CollabSeal deal ka paisa na rakhta hai, na wasool karta hai, na aage bhejta hai, aur koi escrow nahi.",
                "Hum har qadam record karte hain, reminders bhejte hain, aur har brand ka waqt par payment ka record aur dono taraf ke reviews dikhate hain.",
                "Agar kuch ghalat ho jaye to koi bhi party dispute khol sakti hai aur hamari team us ko dekh kar completed ya cancelled band kar sakti hai. Yeh faisla sirf CollabSeal par deal ke status ka hai; yeh aap ke darmiyan kisi qanooni daawe ka faisla nahi.",
                "Paid posts qanoon aur Instagram ke rules ke mutabiq honi chahiye, jis mein unhein saaf tor par paid partnership likhna bhi shamil hai.",
              ],
            },
          ],
        },
        {
          id: "sparks-and-passes",
          title: "Sparks aur passes",
          blocks: [
            {
              list: [
                "Sparks prepaid credits hain jin se brands offers bhejte hain: har offer 1 Spark. Yeh paisa nahi, in ki koi cash value nahi, aur yeh transfer, farokht ya withdraw nahi ho sakte.",
                "Sparks refund nahi hote, siwaye un automatic refunds ke jo CollabSeal mein bane hue hain: creator offer decline kare, aap jawab se pehle offer withdraw karo, ya 72 ghante tak jawab na aaye aur offer expire ho jaye, to Spark wapas aa jata hai.",
                "Brand Pass aur Creator Pass 30 din ke liye extra features kholte hain. Yeh refund nahi hote; active pass ke dauran naya pass lene se 30 din aur jud jate hain.",
                "Qeematein Pakistani rupees mein hain aur payment se pehle dikhai jati hain. Payment JazzCash apni terms ke mutabiq process karta hai.",
                "Agar paise kat gaye magar Sparks ya pass nahi mila, to payment reference ke saath {email} par likho, hum theek kar denge.",
              ],
            },
          ],
        },
        {
          id: "conduct",
          title: "Kya mana hai",
          blocks: [
            {
              list: [
                "Followers, likes ya comments khareedna, ya apni reach aur engagement ke baare mein kisi ko dhoka dena.",
                "Approve kiye hue kaam ki payment na karna, ya accept kiya hua kaam deliver na karna.",
                "Fraud, scams, jaali shanakht, ya kisi aur ka roop dharna.",
                "Harassment, nafrat, dhamkiyan, ya jinsi ya tashaddud wala content.",
                "Ghair qanooni products ya services ki promotion.",
                "Spam, bots se site ka data copy karna, ya CollabSeal ki security todne ya us se bachne ki koshish.",
              ],
            },
            {
              p: "Jo aap post karte ho us ki zimmedari aap ki hai. Jab tak aap ka account khula hai, aap hamein ijazat dete ho ke aap ki profile aur content CollabSeal ke andar (aur aap ke public media-kit page par) dikhayen.",
            },
          ],
        },
        {
          id: "instagram",
          title: "Instagram",
          blocks: [
            {
              p: "Creators ke stats aap ki ijazat se Instagram se aate hain aur Meta ki terms ke tabe hain. Hum guarantee nahi kar sakte ke Instagram ki service hamesha chalti rahe ya bilkul durust ho. Real-ness score public numbers se hamara andaza hai, kisi ke baare mein haqeeqat ka bayan nahi.",
            },
          ],
        },
        {
          id: "suspension",
          title: "Suspension aur account band karna",
          blocks: [
            {
              p: "Jo account in terms ko tode ya doosre users ko khatre mein daale, hum use suspend ya band kar sakte hain, zaroorat ho to baghair warning ke. Suspended account sign in nahi kar sakta aur doosron se chhupa rehta hai. Aap apna account kabhi bhi Settings se delete kar sakte ho, jab aap ki khuli deals mukammal ya band ho jayen. Account delete hone ya terms todne par band hone par bache hue Sparks khatam ho jate hain.",
            },
          ],
        },
        {
          id: "liability",
          title: "Hamari zimmedari",
          blocks: [
            {
              p: "Hum CollabSeal ko chalta aur imaandar rakhne ki poori koshish karte hain, magar yeh jaisa hai waisa diya jata hai. Hum guarantee nahi dete ke aap ko deals milengi, har user sach bolega, ya site kabhi band nahi hogi.",
            },
            {
              p: "Jahan tak qanoon ijazat deta hai, CollabSeal doosre users ke kaam ya kotahi ka zimmedar nahi, jis mein brands aur creators ke darmiyan payments bhi shamil hain, aur na hi bil-wasta nuqsaan jaise munafa ka nuqsaan. Kisi bhi daawe par aap ke liye hamari kul zimmedari us raqam tak mehdood hai jo aap ne us se pehle ke 12 mahine mein CollabSeal ko di. Yahan likhi koi baat un haqooq ko khatam nahi karti jo Pakistani qanoon aap ko deta hai aur jo khatam nahi kiye ja sakte.",
            },
          ],
        },
        {
          id: "changes",
          title: "Tabdeeliyan",
          blocks: [
            {
              p: "CollabSeal ke barhne ke saath hum yeh terms update kar sakte hain. Hum upar wali tareekh badlenge aur aham tabdeeliyan lagu hone se pehle batayenge. Us ke baad CollabSeal use karne ka matlab hai ke aap nayi terms maante ho.",
            },
          ],
        },
        {
          id: "law",
          title: "Qanoon aur jhagre",
          blocks: [
            {
              p: "Yeh terms Pakistan ke qanoon ke tabe hain, aur in se mutaliq kisi bhi jhagre ka faisla Pakistan ki adalatein karti hain. Pehle {email} par likho: zyada tar masle is tarah jaldi hal ho jate hain.",
            },
          ],
        },
      ],
    },
    deletion: {
      metaTitle: "Data deletion",
      title: "Apna data",
      accent: "delete karo.",
      intro:
        "Aap apna CollabSeal account, aur us ke saath ka data, kabhi bhi delete kar sakte ho. Yeh raha tareeqa, aur bilkul kya hota hai.",
      sections: [
        {
          id: "yourself",
          title: "Khud delete karo",
          blocks: [
            {
              steps: [
                "CollabSeal mein sign in karo.",
                "Settings kholo aur neeche Delete account tak jao.",
                "Brands apna password likhein. Sab log confirm karne ke liye DELETE likhein.",
                "Aap har jagah se sign out ho jaoge, aur deletion usi waqt ho jati hai.",
              ],
            },
            {
              p: "Khuli deals (jawab ke intezar mein offers, chalti deals, payment ke intezar mein ya dispute wali) pehle mukammal ya band karni hongi, taake koi deal beech mein na latki rahe.",
            },
          ],
        },
        {
          id: "what-is-deleted",
          title: "Kya delete hota hai",
          blocks: [
            {
              list: [
                "Aap ki email aur password, taake is account mein kabhi dobara sign in na ho sake.",
                "Profile ki details: creators ka naam, bio aur rates; brands ka naam, website, Instagram handle aur about.",
                "Hamare paas rakha hua saara Instagram data: Instagram ka diya hua access, aap ki profile ki maloomat, recent posts aur rozana ke stats.",
                "Aap ki notifications. Brand ki khuli campaigns band ho jati hain.",
              ],
            },
          ],
        },
        {
          id: "what-stays",
          title: "Kya rehta hai",
          blocks: [
            {
              list: [
                "Doosre logon ke saath aap ki deals, chat messages aur reviews unhein nazar aate rehte hain, \"Deleted account\" ya \"Deleted brand\" ke naam se, kyunke yeh un ki history ka bhi hissa hain.",
                "Sparks aur passes ki payments ka record, utni der jitna tax aur accounting ka qanoon kehta hai.",
              ],
            },
            {
              p: "Agar baad mein usi Instagram account se sign in karo, to aap bilkul naye, khaali account se shuru karoge.",
            },
          ],
        },
        {
          id: "by-email",
          title: "Email se kaho",
          blocks: [
            {
              p: "Sign in nahi ho raha? {email} par \"Delete my account\" subject ke saath likho. Apne account wali email se bhejo, ya creators apna Instagram username likhein. Hum confirm karenge ke account aap ka hai, 30 din ke andar delete kar denge (aam tor par is se kaafi pehle), aur ho jane par jawab denge.",
            },
          ],
        },
        {
          id: "instagram",
          title: "Instagram se CollabSeal hatana",
          blocks: [
            {
              p: "Instagram app mein Settings, phir Apps and websites mein ja kar CollabSeal hata do. Is se hamara aap ke Instagram account tak access foran band ho jata hai. Jo data hum pehle rakh chuke hain use bhi delete karne ke liye upar diye gaye tareeqe se apna CollabSeal account delete karo, ya hamein email karo.",
            },
          ],
        },
      ],
    },
  },
};

export const legalCopy: Record<Lang, LegalCopy> = { en, ur };
