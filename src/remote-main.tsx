import ReactDOM from "react-dom/client";
import "./i18n";
import "./styles.css";
import "./remote.css";
import { RemoteLogin } from "./components/RemoteLogin";
ReactDOM.createRoot(document.getElementById("root")!).render(
  <RemoteLogin />,
);
