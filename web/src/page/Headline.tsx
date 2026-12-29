export const Headline = ({ title, about }: { title: string; about?: string }) => (
  <div class="headline">
    <h1>{title}</h1>
    {about && <p>{about}</p>}
  </div>
);
