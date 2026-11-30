export default {
   description: "Adds a button under Home in the server list that marks every server as read (Desktop)",
   version: "1.1.0",
   author: "acasamit, toxin.zero",
   // Reading unread channels, mute states, and marking servers read all go
   // through the client's own commands in `phoenix.discord`.
   permissions: ["discord"],
} satisfies Phoenix.Manifest;
